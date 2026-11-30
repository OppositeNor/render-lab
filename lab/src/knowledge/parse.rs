//! A package's knowledge.toml parsed, its references resolved, and the files of a package and its imports merged into its graph and checked.

use super::*;

/// One file's records, before the merge resolves their references.
struct RawNode {
    key: String,
    title: String,
    summary: String,
    area: String,
    base: bool,
    requires: Vec<String>,
    reading: Vec<String>,
    group: Option<String>,
}

pub(super) struct RawFile {
    nodes: Vec<RawNode>,
    /// key, title text key, area.
    groups: Vec<(String, String, String)>,
    chapters: Vec<(u32, Vec<String>, Vec<String>)>,
    profile: Option<String>,
    known: Vec<String>,
}

fn strings(
    table: &toml_edit::Table,
    field: &str,
    fail: &dyn Fn(String) -> String,
) -> Result<Vec<String>, String> {
    match table.get(field) {
        None => Ok(Vec::new()),
        Some(item) => {
            let list = item
                .as_array()
                .ok_or_else(|| fail(format!("`{field}` is a list of strings")))?;
            list.iter()
                .map(|v| {
                    v.as_str()
                        .map(String::from)
                        .ok_or_else(|| fail(format!("`{field}` is a list of strings")))
                })
                .collect()
        }
    }
}

fn string(
    table: &toml_edit::Table,
    field: &str,
    fail: &dyn Fn(String) -> String,
) -> Result<Option<String>, String> {
    match table.get(field) {
        None => Ok(None),
        Some(item) => item
            .as_str()
            .map(|s| Some(s.to_string()))
            .ok_or_else(|| fail(format!("`{field}` is a string"))),
    }
}

pub(super) fn parse(text: &str, at: &str) -> Result<RawFile, String> {
    let fail = |m: String| format!("knowledge: {at}: {m}");
    let document =
        toml_edit::Document::parse(text.to_string()).map_err(|e| fail(format!("parse: {e}")))?;
    let table = document.as_table();
    if let Some((key, _)) = table
        .iter()
        .find(|(k, _)| !["topic", "group", "chapter", "audience"].contains(k))
    {
        return Err(fail(format!(
            "unknown key `{key}` (a knowledge file has topic, group, chapter, audience)"
        )));
    }
    let tables = |name: &str| -> Result<Vec<&toml_edit::Table>, String> {
        match table.get(name) {
            None => Ok(Vec::new()),
            Some(item) => Ok(item
                .as_array_of_tables()
                .ok_or_else(|| fail(format!("`{name}` is a list of `[[{name}]]` tables")))?
                .iter()
                .collect()),
        }
    };
    let mut nodes = Vec::new();
    for t in tables("topic")? {
        nodes.push(parse_topic(t, &fail)?);
    }
    let mut groups = Vec::new();
    for t in tables("group")? {
        groups.push(parse_group(t, &fail)?);
    }
    let mut chapters = Vec::new();
    for t in tables("chapter")? {
        if let Some((key, _)) = t
            .iter()
            .find(|(k, _)| !["number", "demos", "requires"].contains(k))
        {
            return Err(fail(format!(
                "a chapter has no field `{key}` (it has number, demos, requires)"
            )));
        }
        let number = t
            .get("number")
            .and_then(|n| n.as_integer())
            .filter(|n| *n > 0)
            .ok_or_else(|| fail("a chapter needs `number`, a positive integer".into()))?
            as u32;
        let f = |m: String| fail(format!("chapter {number}: {m}"));
        chapters.push((
            number,
            strings(t, "demos", &f)?,
            strings(t, "requires", &f)?,
        ));
    }
    let (profile, known) = match table.get("audience") {
        None => (None, Vec::new()),
        Some(item) => {
            let t = item
                .as_table()
                .ok_or_else(|| fail("`audience` is a table".into()))?;
            if let Some((key, _)) = t.iter().find(|(k, _)| !["profile", "known"].contains(k)) {
                return Err(fail(format!(
                    "the audience has no field `{key}` (it has profile, known)"
                )));
            }
            (string(t, "profile", &fail)?, strings(t, "known", &fail)?)
        }
    };
    Ok(RawFile {
        nodes,
        groups,
        chapters,
        profile,
        known,
    })
}

/// A `[[topic]]` of a knowledge file, its fields checked.
fn parse_topic(t: &toml_edit::Table, fail: &dyn Fn(String) -> String) -> Result<RawNode, String> {
    const FIELDS: &[&str] = &[
        "key",
        "title-text",
        "summary-text",
        "area",
        "base",
        "requires",
        "reading",
        "group",
    ];
    if let Some((key, _)) = t.iter().find(|(k, _)| !FIELDS.contains(k)) {
        return Err(fail(format!(
            "a topic has no field `{key}` (it has {})",
            FIELDS.join(", ")
        )));
    }
    let key = string(t, "key", &fail)?.ok_or_else(|| fail("a topic needs `key`".into()))?;
    let f = |m: String| fail(format!("topic `{key}`: {m}"));
    if key.is_empty()
        || !key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(f("a key is lower-case letters, digits, and `-`".into()));
    }
    let area = string(t, "area", &f)?.ok_or_else(|| f("needs `area`".into()))?;
    if !AREAS.contains(&area.as_str()) {
        return Err(f(format!(
            "area `{area}` is not one of {}",
            AREAS.join(", ")
        )));
    }
    Ok(RawNode {
        title: string(t, "title-text", &f)?.ok_or_else(|| f("needs `title-text`".into()))?,
        summary: string(t, "summary-text", &f)?.ok_or_else(|| f("needs `summary-text`".into()))?,
        area,
        base: t
            .get("base")
            .map(|b| {
                b.as_bool()
                    .ok_or_else(|| f("`base` is true or false".into()))
            })
            .transpose()?
            .unwrap_or(false),
        requires: strings(t, "requires", &f)?,
        reading: strings(t, "reading", &f)?,
        group: string(t, "group", &f)?,
        key,
    })
}

/// A `[[group]]` of a knowledge file: its key, its title's text key, its area.
fn parse_group(
    t: &toml_edit::Table,
    fail: &dyn Fn(String) -> String,
) -> Result<(String, String, String), String> {
    if let Some((key, _)) = t
        .iter()
        .find(|(k, _)| !["key", "title-text", "area"].contains(k))
    {
        return Err(fail(format!(
            "a group has no field `{key}` (it has key, title-text, area)"
        )));
    }
    let key = string(t, "key", &fail)?.ok_or_else(|| fail("a group needs `key`".into()))?;
    let f = |m: String| fail(format!("group `{key}`: {m}"));
    let area = string(t, "area", &f)?.ok_or_else(|| f("needs `area`".into()))?;
    if !AREAS.contains(&area.as_str()) {
        return Err(f(format!(
            "area `{area}` is not one of {}",
            AREAS.join(", ")
        )));
    }
    Ok((
        key.clone(),
        string(t, "title-text", &f)?.ok_or_else(|| f("needs `title-text`".into()))?,
        area,
    ))
}

/// The full node name a reference in `package`'s topics names.
fn resolve(package: &Package, imported: &[Package], reference: &str) -> Result<String, String> {
    match reference.split_once('#') {
        None => Ok(format!("{}.knowledge#{reference}", package.name)),
        Some((resource, key)) => {
            let full = packages::resolve(package, imported, resource)?;
            if !full.ends_with(".knowledge") {
                return Err(format!(
                    "`{reference}` names `{full}`, not a package's `knowledge`"
                ));
            }
            Ok(format!("{full}#{key}"))
        }
    }
}

/// Merges parsed files (each with its package, in import order) into the
/// graph of `package`, checking it. `text` turns a package's text key into text.
pub(super) fn merge(
    package: &str,
    files: Vec<(&Package, RawFile)>,
    all: &[Package],
    text: &dyn Fn(&str, &str) -> String,
) -> Result<Graph, String> {
    let mut graph = Graph {
        package: package.to_string(),
        ..Default::default()
    };
    let (index, group_index) = index_topics(&mut graph, &files, text)?;
    let mut start = 0;
    for (p, file) in &files {
        // A package resolves names against the packages loaded before it (`all` up to its own place).
        let at = all
            .iter()
            .position(|o| o.name == p.name)
            .unwrap_or(all.len());
        for (i, node) in file.nodes.iter().enumerate() {
            // A topic in a group must share the group's area.
            let Some(reference) = &node.group else {
                continue;
            };
            let id = resolve(p, &all[..at], reference)
                .map_err(|e| format!("knowledge: {}: {e}", p.name))?;
            let g = *group_index
                .get(&id)
                .ok_or_else(|| format!("knowledge: {}: `{}`: no group `{id}`", p.name, node.key))?;
            if graph.groups[g].area != node.area {
                return Err(format!(
                    "knowledge: {}: `{}` is in area {}, its group `{}` in {}",
                    p.name, node.key, node.area, graph.groups[g].key, graph.groups[g].area
                ));
            }
            graph.nodes[start + i].group = Some(g);
        }
        start += file.nodes.len();
    }
    let lookup = |p: &Package, reference: &str| -> Result<usize, String> {
        let at = all
            .iter()
            .position(|o| o.name == p.name)
            .unwrap_or(all.len());
        let id =
            resolve(p, &all[..at], reference).map_err(|e| format!("knowledge: {}: {e}", p.name))?;
        index
            .get(&id)
            .copied()
            .ok_or_else(|| format!("knowledge: {}: no topic `{id}`", p.name))
    };
    let mut start = 0;
    for (p, file) in &files {
        for (i, node) in file.nodes.iter().enumerate() {
            // A topic's requirements are topics; a base requires nothing, and every other topic something.
            let requires = node
                .requires
                .iter()
                .map(|r| lookup(p, r))
                .collect::<Result<Vec<_>, _>>()?;
            if node.base != requires.is_empty() {
                let why = if node.base {
                    "a base requires nothing"
                } else {
                    "a topic that is not a base requires something"
                };
                return Err(format!("knowledge: {}: `{}`: {why}", p.name, node.key));
            }
            graph.nodes[start + i].requires = requires;
        }
        start += file.nodes.len();
        // An imported package's chapters and audience are its own investigation's.
        if p.name == package {
            for (number, demos, requires) in &file.chapters {
                if graph.chapters.iter().any(|c| c.number == *number) {
                    return Err(format!(
                        "knowledge: {package}: chapter {number} is declared twice"
                    ));
                }
                if requires.is_empty() {
                    return Err(format!(
                        "knowledge: {package}: chapter {number} requires nothing (leave a recap chapter out)"
                    ));
                }
                let requires = requires
                    .iter()
                    .map(|r| lookup(p, r))
                    .collect::<Result<Vec<_>, _>>()?;
                graph.chapters.push(Chapter {
                    number: *number,
                    demos: demos.clone(),
                    requires,
                });
            }
            graph.profile = file.profile.clone();
            graph.known = file
                .known
                .iter()
                .map(|r| lookup(p, r))
                .collect::<Result<Vec<_>, _>>()?;
        }
    }
    graph.chapters.sort_by_key(|c| c.number);
    check_graph(&graph, package)?;
    Ok(graph)
}

/// Where each topic (or each group) is in the graph, by its full name.
type Places = BTreeMap<String, usize>;

/// The files' topics and groups added to `graph` (each declared once; only render_lab declares the bases):
/// where each topic is, and where each group is, by full name.
fn index_topics(
    graph: &mut Graph,
    files: &[(&Package, RawFile)],
    text: &dyn Fn(&str, &str) -> String,
) -> Result<(Places, Places), String> {
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    for (p, file) in files {
        for node in &file.nodes {
            let id = format!("{}.knowledge#{}", p.name, node.key);
            if index.contains_key(&id) {
                return Err(format!(
                    "knowledge: {}: the topic `{}` is declared twice",
                    p.name, node.key
                ));
            }
            if node.base && p.name != "render_lab" {
                return Err(format!(
                    "knowledge: {}: `{}` is a base; only render_lab declares the bases",
                    p.name, node.key
                ));
            }
            index.insert(id.clone(), graph.nodes.len());
            graph.nodes.push(Node {
                id,
                package: p.name.clone(),
                key: node.key.clone(),
                title: text(&p.name, &node.title),
                summary: text(&p.name, &node.summary),
                area: node.area.clone(),
                base: node.base,
                requires: Vec::new(),
                reading: node.reading.clone(),
                group: None,
            });
        }
    }
    let mut group_index: BTreeMap<String, usize> = BTreeMap::new();
    for (p, file) in files {
        for (key, title, area) in &file.groups {
            let id = format!("{}.knowledge#{}", p.name, key);
            if group_index.contains_key(&id) || index.contains_key(&id) {
                return Err(format!(
                    "knowledge: {}: `{key}` is declared twice (a group's key is not a topic's)",
                    p.name
                ));
            }
            group_index.insert(id.clone(), graph.groups.len());
            graph.groups.push(Group {
                id,
                key: key.clone(),
                title: text(&p.name, title),
                area: area.clone(),
            });
        }
    }
    Ok((index, group_index))
}

/// Refuses a merged graph whose requirements form a cycle or repeat what another requirement implies, whose
/// bases are not three, or a chapter requirement another one implies.
fn check_graph(graph: &Graph, package: &str) -> Result<(), String> {
    let requires = graph.requires();
    if let Some(c) = cycle(&requires) {
        return Err(format!(
            "knowledge: {package}: the requirements form a cycle: {}",
            c.iter()
                .map(|&i| graph.nodes[i].id.as_str())
                .collect::<Vec<_>>()
                .join(" → ")
        ));
    }
    if let Some((n, r)) = redundant(&requires).first() {
        return Err(format!(
            "knowledge: {package}: `{}` requires `{}`, which another of its requirements already does (remove it)",
            graph.nodes[*n].id, graph.nodes[*r].id
        ));
    }
    let bases = graph.bases();
    if graph.nodes.iter().any(|n| n.package == "render_lab") && bases.len() != 3 {
        return Err(format!(
            "knowledge: render_lab declares {} bases (it declares three)",
            bases.len()
        ));
    }
    for chapter in &graph.chapters {
        // A chapter, as one more node of the graph, may not require what another of its requirements already does.
        let mut with = requires.clone();
        with.push(chapter.requires.clone());
        if let Some((_, r)) = redundant(&with)
            .into_iter()
            .find(|(n, _)| *n == with.len() - 1)
        {
            return Err(format!(
                "knowledge: {package}: chapter {} requires `{}`, which another of its requirements already does (remove it)",
                chapter.number, graph.nodes[r].id
            ));
        }
    }
    Ok(())
}
