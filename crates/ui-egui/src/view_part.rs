//! A Model view of one part: a view whose subject names a placement of a component, and which
//! shows that placement's bodies alone, in the view's own window or tile (Open in New Window on
//! a placement). The design is one: the view shows the same model as every other view of it, so
//! a change made in either shows in both. Unlike Isolate, which hides the other parts in every
//! view, nothing of it is kept in what the design hides (`Session::visibility`).
//!
//! While such a view is drawn, and while its camera is fitted, the bodies outside its part are
//! hidden for that work alone ([`shown`]): the viewport's own code then draws, picks and frames
//! what it is given, as it is given a view's own camera and sections
//! (`documents::with_view_look`). Views of no part are drawn exactly as before.

use std::collections::HashSet;

use serde_json::json;
use solidcraft_views::{DesignView, ViewKind};

use crate::SolveApp;

/// What starts the subject of a Model view of one part: the placement's path follows, as its
/// occurrence ids from the root, separated by commas.
const SUBJECT: &str = "part:";

/// The subject of a Model view of the placement at `path`.
fn subject(path: &[u64]) -> String {
    let ids: Vec<String> = path.iter().map(u64::to_string).collect();
    format!("{SUBJECT}{}", ids.join(","))
}

/// The placement `view` shows alone; none for a view of the whole design.
fn path_of(view: &DesignView) -> Option<Vec<u64>> {
    if view.kind != ViewKind::Model {
        return None;
    }
    let ids = view.subject.as_deref()?.strip_prefix(SUBJECT)?;
    let path: Vec<u64> = ids.split(',').map(|id| id.parse().ok()).collect::<Option<_>>()?;
    (!path.is_empty()).then_some(path)
}

/// The placement the view being drawn or handled now shows alone: a tile's or a card's view
/// while it stands in for the shown one (`documents::with_view_look`), else the shown view.
fn current(app: &SolveApp) -> Option<Vec<u64>> {
    let id = app.viewport.compass_view.unwrap_or_else(|| app.docs.views.active().id);
    app.docs.views.get(id).and_then(path_of)
}

/// Run `work` (drawing the view, fitting its camera) with only the part of the view at hand
/// shown: every other body the design shows is hidden while `work` runs, and shown again after.
/// A view of the whole design, and a part that no longer exists, run `work` as it is.
///
/// Only what was hidden here is shown again, so what a command run inside `work` hides or shows
/// stays as the command left it.
pub(crate) fn shown<T>(app: &mut SolveApp, work: impl FnOnce(&mut SolveApp) -> T) -> T {
    let Some(path) = current(app) else { return work(app) };
    let Ok(part) = app.session.occurrence_bodies_shared(&path, true) else { return work(app) };
    let part: HashSet<&str> = part.iter().map(String::as_str).collect();
    let world = crate::open_meshing::session_world(&app.session);
    let added: HashSet<String> = {
        let hidden: HashSet<&str> = app.session.visibility.hidden_bodies.iter().map(String::as_str).collect();
        world.bodies.iter().map(|b| b.name.as_str()).filter(|name| !part.contains(name) && !hidden.contains(name)).map(str::to_owned).collect()
    };
    if added.is_empty() {
        return work(app);
    }
    app.session.visibility.hidden_bodies.extend(added.iter().cloned());
    let out = work(app);
    app.session.visibility.hidden_bodies.retain(|name| !added.contains(name));
    out
}

/// Open the placement at `path` in a view of its own, in a new window where the app has windows
/// (else as a view of the design's tab): the view is named after the part, shows the part alone
/// and starts fitted to it. A part that has such a view already gets that view shown again.
pub(crate) fn open(app: &mut SolveApp, path: &[u64]) {
    let Ok(placement) = app.session.occurrence_placement(path) else { return };
    let name = app.session.doc.components.iter().find(|c| c.id == placement.component).map(|c| c.name.clone());
    let subject = subject(path);
    // One in another window already: that window comes forward.
    let elsewhere = crate::view_windows::detached_views(app).find(|(_, view)| view.subject.as_deref() == Some(subject.as_str())).map(|(_, v)| v.id);
    if let Some(id) = elsewhere {
        let _ = crate::view_windows::focus_view(app, id, None);
        return;
    }
    let before = app.docs.views.len();
    let id = crate::documents::view_open(app, ViewKind::Model, Some(subject.clone()), true);
    if app.docs.views.get(id).and_then(path_of).is_none() {
        // No view was added (the design is at its limit of views, or keeps Model views out of
        // its tabs): nothing shows the part alone.
        return;
    }
    if app.docs.views.len() > before {
        if let Some(name) = name {
            crate::documents::change_views(app, |views| {
                views.rename(id, &name);
            });
        }
        // The new view is the shown one: its camera starts on its part.
        app.frame_view(true);
        if let Some(animation) = app.cam_anim.take() {
            app.cam = animation.to;
        }
        crate::documents::keep_look(app);
    }
    if crate::view_windows::supports_pop_out(app) && app.docs.views.len() > 1 {
        let _ = crate::view_windows::detach(app, id, &json!({}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_views_subject_reads_back_as_its_placement() {
        let view = |kind, subject: Option<&str>| DesignView {
            editing: None,
            id: 1,
            kind,
            name: "Part".into(),
            subject: subject.map(str::to_owned),
            spec: None,
            compass: true,
        };
        assert_eq!(subject(&[4, 17]), "part:4,17");
        assert_eq!(path_of(&view(ViewKind::Model, Some("part:4,17"))), Some(vec![4, 17]));
        // A view of the whole design, a sheet's subject, and a subject that is no path.
        assert_eq!(path_of(&view(ViewKind::Model, None)), None);
        assert_eq!(path_of(&view(ViewKind::Sheet, Some("part:4,17"))), None);
        for other in ["part:", "part:4,x", "sheet:1", "4,17"] {
            assert_eq!(path_of(&view(ViewKind::Model, Some(other))), None, "{other}");
        }
    }
}
