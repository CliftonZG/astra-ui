//! NeXTSTEP / AppKit-inspired **Responder Chain** for zero-prop-drilling command routing.
//!
//! Instead of threading `on_undo`, `on_zoom`, `on_play_pause`, or `on_reset` callbacks
//! through deeply nested views, semantic [`Command`]s bubble upward from the focused
//! [`ResponderId`] to the first ancestor that handles them. Toolbars and menus can also
//! query [`ResponderChain::can_handle`] to auto-enable or disable controls dynamically.

use astra_widgets::ViewNode;
use std::collections::{BTreeMap, BTreeSet};

/// Identifier of a node participating in the responder chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResponderId(pub u64);

/// High-level semantic UI command routed up the responder chain.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Command {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    PlayPause,
    Reset,
    Save,
    Delete,
    Custom(String),
}

/// Outcome returned by a responder handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandResult {
    /// Command was consumed; stop bubbling.
    Handled,
    /// Command was not handled here; continue to parent responder.
    Bubble,
}

type CommandHandler = Box<dyn FnMut(&Command) -> CommandResult>;
type CommandValidator = Box<dyn Fn(&Command) -> bool>;

struct ResponderEntry {
    handler: CommandHandler,
    validator: Option<CommandValidator>,
}

/// Hierarchical command router walking upward from the focused responder.
#[derive(Default)]
pub struct ResponderChain {
    parents: BTreeMap<ResponderId, ResponderId>,
    responders: BTreeMap<ResponderId, ResponderEntry>,
}

impl ResponderChain {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Declares that `child` bubbles unhandled commands to `parent`.
    pub fn set_parent(&mut self, child: ResponderId, parent: ResponderId) {
        if child != parent {
            self.parents.insert(child, parent);
        }
    }

    /// Populates parent links automatically from a mounted [`ViewNode`] hierarchy.
    pub fn sync_from_view_node(&mut self, root: &ViewNode) {
        self.parents.clear();
        self.walk_view_node(root);
    }

    fn walk_view_node(&mut self, node: &ViewNode) {
        let parent_id = ResponderId(node.id.0);
        for child in &node.children {
            let child_id = ResponderId(child.id.0);
            if child_id != parent_id {
                self.parents.insert(child_id, parent_id);
            }
            self.walk_view_node(child);
        }
    }

    /// Registers a command handler for `id`.
    pub fn register(
        &mut self,
        id: ResponderId,
        handler: impl FnMut(&Command) -> CommandResult + 'static,
    ) {
        self.responders.insert(
            id,
            ResponderEntry {
                handler: Box::new(handler),
                validator: None,
            },
        );
    }

    /// Registers a command handler paired with a read-only `can_handle` validator
    /// (so menus/toolbars can reflect command availability without side effects).
    pub fn register_with_validator(
        &mut self,
        id: ResponderId,
        validator: impl Fn(&Command) -> bool + 'static,
        handler: impl FnMut(&Command) -> CommandResult + 'static,
    ) {
        self.responders.insert(
            id,
            ResponderEntry {
                handler: Box::new(handler),
                validator: Some(Box::new(validator)),
            },
        );
    }

    /// Removes a responder handler and its parent link.
    pub fn unregister(&mut self, id: ResponderId) {
        self.responders.remove(&id);
        self.parents.remove(&id);
    }

    /// Dispatches `cmd` starting at `first_responder` and bubbling up through ancestors.
    ///
    /// Returns the [`ResponderId`] that consumed the command, or `None` if unhandled.
    pub fn dispatch(&mut self, first_responder: ResponderId, cmd: &Command) -> Option<ResponderId> {
        let mut cursor = Some(first_responder);
        let mut visited = BTreeSet::new();

        while let Some(id) = cursor {
            if !visited.insert(id) {
                break; // Cycle protection
            }
            if let Some(entry) = self.responders.get_mut(&id) {
                if (entry.handler)(cmd) == CommandResult::Handled {
                    return Some(id);
                }
            }
            cursor = self.parents.get(&id).copied();
        }
        None
    }

    /// Returns `true` if any responder on the path from `first_responder` to the root
    /// declares that it can handle `cmd`.
    #[must_use]
    pub fn can_handle(&self, first_responder: ResponderId, cmd: &Command) -> bool {
        let mut cursor = Some(first_responder);
        let mut visited = BTreeSet::new();

        while let Some(id) = cursor {
            if !visited.insert(id) {
                break;
            }
            if let Some(entry) = self.responders.get(&id) {
                if let Some(v) = &entry.validator {
                    if v(cmd) {
                        return true;
                    }
                }
            }
            cursor = self.parents.get(&id).copied();
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn responder_chain_bubbles_to_nearest_handling_ancestor() {
        let log = Rc::new(RefCell::new(Vec::<String>::new()));
        let mut chain = ResponderChain::new();
        let app = ResponderId(1);
        let canvas = ResponderId(2);
        let node = ResponderId(3);

        chain.set_parent(canvas, app);
        chain.set_parent(node, canvas);

        let l1 = Rc::clone(&log);
        chain.register_with_validator(
            app,
            |c| matches!(c, Command::Save | Command::Undo),
            move |c| match c {
                Command::Save | Command::Undo => {
                    l1.borrow_mut().push(format!("app:{c:?}"));
                    CommandResult::Handled
                }
                _ => CommandResult::Bubble,
            },
        );

        let l2 = Rc::clone(&log);
        chain.register_with_validator(
            canvas,
            |c| matches!(c, Command::ZoomIn | Command::Undo),
            move |c| match c {
                Command::ZoomIn | Command::Undo => {
                    l2.borrow_mut().push(format!("canvas:{c:?}"));
                    CommandResult::Handled
                }
                _ => CommandResult::Bubble,
            },
        );

        assert!(chain.can_handle(node, &Command::Save));
        assert!(!chain.can_handle(node, &Command::Delete));

        // Undo is shadowed by canvas (closer ancestor than app)
        assert_eq!(chain.dispatch(node, &Command::Undo), Some(canvas));
        // Save bubbles past canvas to app
        assert_eq!(chain.dispatch(node, &Command::Save), Some(app));
        // Delete is unhandled
        assert_eq!(chain.dispatch(node, &Command::Delete), None);

        assert_eq!(*log.borrow(), vec!["canvas:Undo", "app:Save"]);
    }

    #[test]
    fn responder_chain_guards_against_cycles() {
        let mut chain = ResponderChain::new();
        let a = ResponderId(10);
        let b = ResponderId(20);
        chain.set_parent(a, b);
        chain.set_parent(b, a);
        assert_eq!(chain.dispatch(a, &Command::Reset), None);
        assert!(!chain.can_handle(a, &Command::Reset));
    }
}
