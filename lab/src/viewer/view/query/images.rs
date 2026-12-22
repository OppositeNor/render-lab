//! What `read` reads besides the frame and its views, the same in every host: a resource as the frame leaves it
//! (`resource:<name>`, the resources card's), a published image (`image:<key>`), and every target a viewer
//! offers (`images.list`).

use super::*;
use crate::utility::inset::Picture;

/// The node right after which `resource` holds what the frame made of it (its last writer that runs every
/// frame, as its card in the resources panel shows it).
pub(crate) fn last_writer(
    investigation: &'static dyn Investigation,
    resource: &str,
) -> Result<String, SessionError> {
    let graph = crate::graph::FrameGraph::new(investigation.scene_shading(), &[]);
    let unknown = || SessionError::UnknownResource {
        resource: resource.to_string(),
        known: graph.resources.iter().map(|r| r.name.to_string()).collect(),
    };
    if graph.resource(resource).is_none() {
        return Err(unknown());
    }
    let node = graph.last_user(resource).ok_or_else(unknown)?;
    Ok(graph.nodes[node].name.to_string())
}

/// The published image `key`: a picture the last frame carries (`FrameContent::images`), or a PNG resource by
/// its full key.
pub(crate) fn published_image(
    app: &Viewer,
    investigation: &'static dyn Investigation,
    key: &str,
) -> Result<Image, SessionError> {
    let carried = app
        .window
        .last_content
        .as_ref()
        .and_then(|content| content.images.iter().find(|(name, _)| name == key));
    if let Some((_, inset)) = carried {
        return picture_image(app, &inset.picture);
    }
    if is_png_resource(key) {
        return png_resource(key);
    }
    if investigation.images().iter().any(|spec| spec.key == key) {
        return Err(SessionError::Io(format!(
            "`{key}` is published, but the demonstration does not draw it now (open one that shows it)"
        )));
    }
    Err(SessionError::UnknownImage {
        image: key.to_string(),
        known: image_names(app, investigation),
    })
}

/// A picture's pixels: its own, a texture the renderer can read back (an inspector's), or a PNG resource's.
fn picture_image(app: &Viewer, picture: &Picture) -> Result<Image, SessionError> {
    match picture {
        Picture::Pixels { size, rgba, .. } => {
            let size = [size[0] as u32, size[1] as u32];
            Ok(whole(rgba.to_vec(), size))
        }
        Picture::Texture(name) => {
            let (rgba, size) = app.renderer().read_inspection(name).ok_or_else(|| {
                SessionError::Io(format!("the texture `{name}` cannot be read back"))
            })?;
            Ok(whole(rgba, size))
        }
        Picture::Resource(key) => png_resource(key),
    }
}

/// An image that is all of itself.
fn whole(rgba: Vec<u8>, size: [u32; 2]) -> Image {
    Image {
        rgba,
        size,
        rect: None,
        frame: size,
    }
}

fn is_png_resource(key: &str) -> bool {
    crate::resources::find(key).is_some_and(|r| r.path().extension().is_some_and(|e| e == "png"))
}

/// The PNG resource `key`, decoded to RGBA.
fn png_resource(key: &str) -> Result<Image, SessionError> {
    let resource = crate::resources::find(key)
        .ok_or_else(|| SessionError::Io(format!("no resource `{key}`")))?;
    let (rgba, size) = crate::rpc::image::decode_png(resource.bytes())
        .map_err(|e| SessionError::Io(format!("decoding `{key}`: {e:#}")))?;
    Ok(whole(rgba, size))
}

/// The keys `image:` takes for `app` now: the published images the last frame carries, and the PNG resources
/// of its investigation's package.
pub(crate) fn image_names(app: &Viewer, investigation: &'static dyn Investigation) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    if let Some(content) = app.window.last_content.as_ref() {
        names.extend(content.images.iter().map(|(name, _)| name.clone()));
    }
    let prefix = format!("{}.", crate::investigations::package_of(investigation));
    names.extend(
        crate::resources::all()
            .iter()
            .filter(|r| r.id().starts_with(&prefix) && is_png_resource(r.id()))
            .map(|r| r.id().to_string()),
    );
    names.sort();
    names.dedup();
    names
}

/// The targets `read` takes on `app` now, each with its kind (`images.list`): its PNG resources are only the
/// investigation's package's, though `read` takes another package's by its full key.
pub(crate) fn targets(
    app: &Viewer,
    investigation: &'static dyn Investigation,
) -> Vec<(String, &'static str)> {
    let mut targets = vec![
        ("frame".to_string(), "frame"),
        ("viewport".to_string(), "view"),
    ];
    targets.extend(
        view_names(app)
            .into_iter()
            .map(|name| (format!("view:{name}"), "view")),
    );
    let graph = crate::graph::FrameGraph::new(investigation.scene_shading(), &[]);
    for resource in &graph.resources {
        // The frame itself is read as `frame`; the inspector refuses it.
        if resource.name == "frame" || graph.last_user(resource.name).is_none() {
            continue;
        }
        targets.push((format!("resource:{}", resource.name), "resource"));
        for node in &graph.nodes {
            let key = format!("{}.{}", node.name, resource.name);
            if graph.inspected(&key).is_ok() {
                targets.push((key, "inspect"));
            }
        }
    }
    targets.extend(
        image_names(app, investigation)
            .into_iter()
            .map(|name| (format!("image:{name}"), "image")),
    );
    targets
}
