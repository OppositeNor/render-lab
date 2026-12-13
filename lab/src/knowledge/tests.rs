use super::*;

/// 0, 1 bases; 2 ← 0; 3 ← 2; 4 ← 1; 5 ← 3, 4; 6 ← 0; 7 ← 5, 6 (a skip edge from 6).
fn sample() -> Vec<Vec<usize>> {
    vec![
        vec![],
        vec![],
        vec![0],
        vec![2],
        vec![1],
        vec![3, 4],
        vec![0],
        vec![5, 6],
    ]
}

#[test]
fn cycles_and_redundant_edges() {
    assert!(cycle(&sample()).is_none());
    assert!(cycle(&[vec![1], vec![0]]).is_some());
    assert!(redundant(&sample()).is_empty());
    // 3 ← 0 is implied by 3 ← 2 ← 0.
    let mut g = sample();
    g[3].push(0);
    assert_eq!(redundant(&g), vec![(3, 0)]);
}

#[test]
fn partition_of_a_skip_edge() {
    let g = sample();
    let p = partition(&g, &[0, 1], &[(1, vec![7])], &[2]);
    // Known: 0, 1, 2; the level: 3, 4, 6 (requirements all known); taught: 5, 7.
    assert_eq!(
        (0..8).filter(|&i| p.known[i]).collect::<Vec<_>>(),
        [0, 1, 2]
    );
    assert_eq!(p.level, [3, 4, 6]);
    assert_eq!(p.teach, [5, 7]);
    assert!(p.carries.is_empty());
    // With 3 known, 5 has one requirement known (3) and one not (4): a carry.
    let p = partition(&g, &[0, 1], &[(1, vec![7])], &[3]);
    assert_eq!(p.level, [4, 6]);
    assert_eq!(p.carries, [(3, Carry::Node(5))]);
}

/// For every known set, the level is an antichain, and in the subdivided
/// graph (one carry vertex per edge from a known node to one beyond the
/// level) the level and the carries separate the known set from the
/// rest: no other edge joins them.
#[test]
fn level_and_carries_separate() {
    let g = sample();
    let n = g.len();
    let anc: Vec<Vec<bool>> = (0..n).map(|i| ancestors(&g, &[i])).collect();
    for mask in 0u32..(1 << n) {
        let known: Vec<usize> = (0..n).filter(|&i| mask & (1 << i) != 0).collect();
        let p = partition(&g, &[0, 1], &[(1, vec![7])], &known);
        for &a in &p.level {
            for &b in &p.level {
                assert!(
                    a == b || !anc[a][b],
                    "level not an antichain: {a} requires {b}"
                );
            }
        }
        for (i, reqs) in g.iter().enumerate() {
            for &r in reqs {
                if p.known[r] && p.teach.contains(&i) {
                    assert!(
                        p.carries.contains(&(r, Carry::Node(i))),
                        "{r} → {i} crosses without a carry"
                    );
                }
                assert!(
                    !(p.known[i] && !p.known[r]),
                    "known {i} requires unknown {r}"
                );
            }
        }
    }
}

#[test]
fn layout_places_every_node() {
    let mut graph = Graph::default();
    for (i, reqs) in sample().into_iter().enumerate() {
        graph.nodes.push(Node {
            id: format!("t#{i}"),
            package: "t".into(),
            key: i.to_string(),
            title: format!("node {i}"),
            summary: String::new(),
            area: "gpu".into(),
            base: reqs.is_empty(),
            requires: reqs,
            reading: Vec::new(),
            group: None,
        });
    }
    // Two groups: 2, 3 (ranks 1-2) and 5, 7 (ranks 3-4); 4 and 6 loose.
    for (key, members) in [("a", [2, 3]), ("b", [5, 7])] {
        graph.groups.push(Group {
            id: format!("t#{key}"),
            key: key.into(),
            title: key.into(),
            area: "gpu".into(),
        });
        for m in members {
            graph.nodes[m].group = Some(graph.groups.len() - 1);
        }
    }
    let v = graph.view(&|t| t.len() as f32 * 0.6, None);
    let x = |i: usize| v.laid.rects[v.local[i].unwrap()].center().x;
    assert_eq!(v.laid.rects.len(), 8);
    for (i, node) in graph.nodes.iter().enumerate() {
        for &r in &node.requires {
            assert!(x(r) < x(i), "{r} is not left of {i}");
        }
    }
    // Each group's box holds its members and no other node.
    assert_eq!(v.laid.boxes.len(), 2);
    for &(c, b) in &v.laid.boxes {
        let g = v.groups[c].expect("a boxed cluster is a group");
        for (i, node) in graph.nodes.iter().enumerate() {
            let inside = b.contains(v.laid.rects[v.local[i].unwrap()].center());
            assert_eq!(inside, node.group == Some(g), "node {i} and group {g}");
        }
    }
    // The compact view of 0, 2, 3 (closed under requirements): their edges only, group a's box alone.
    let visible: Vec<bool> = (0..8).map(|i| [0, 2, 3].contains(&i)).collect();
    let v = graph.view(&|t| t.len() as f32 * 0.6, Some(&visible));
    assert_eq!(v.shown, [0, 2, 3]);
    assert_eq!(
        v.graph
            .edges
            .iter()
            .map(|e| (v.shown[e.from], v.shown[e.to]))
            .collect::<Vec<_>>(),
        [(0, 2), (2, 3)]
    );
    assert_eq!(
        v.laid
            .boxes
            .iter()
            .map(|b| v.groups[b.0])
            .collect::<Vec<_>>(),
        [Some(0)]
    );
    assert!(v.laid.rects[1].center().x < v.laid.rects[2].center().x);
}

/// Every package's graph merges, and its audience checks, from the
/// checkout's sources (the run time reads the built copies).
#[test]
fn package_graphs_check() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    let scan = packages::scan(root, &root.join("packages")).unwrap();
    // Every source package with a graph is active, so none is left unchecked.
    for (p, missing) in &scan.waiting {
        assert!(
            !p.dir.join("knowledge.toml").is_file(),
            "{} waits: {}",
            p.name,
            missing
                .iter()
                .map(|m| m.describe())
                .collect::<Vec<_>>()
                .join("; ")
        );
    }
    let has_graph = |name: &str| {
        root.join("packages")
            .join(name)
            .join("knowledge.toml")
            .is_file()
    };
    if let Some((name, error)) = scan.refused.iter().find(|(name, _)| has_graph(name)) {
        panic!("{name} was refused: {error}");
    }
    let all = scan.active;
    let graphs = all
        .iter()
        .filter(|p| p.name != "render_lab" && p.dir.join("knowledge.toml").is_file())
        .map(|p| p.name.as_str());
    for package in graphs {
        let mut files = Vec::new();
        for p in all
            .iter()
            .filter(|p| p.name == package || p.name == "render_lab")
        {
            let path = p.dir.join("knowledge.toml");
            files.push((
                p,
                parse(
                    &std::fs::read_to_string(&path).unwrap(),
                    &path.display().to_string(),
                )
                .unwrap(),
            ));
        }
        let graph = merge(package, files, &all, &|_, key| key.to_string())
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(!graph.chapters.is_empty(), "{package} has no chapters");
        let problems = graph.check(&[]);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}
