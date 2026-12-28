//! Generic transactional undo/redo command history for enterprise desktop and form workflows.
//!
//! Supports arbitrary app-level mutations, bounded stack depth, human-readable labels
//! for Edit menus (`Undo Delete Row` / `Redo Delete Row`), and atomic grouped transactions
//! that undo/redo as a single step or roll back cleanly on failure.

/// Single reversible application mutation executed through [`CommandHistory`].
pub trait UndoableCommand {
    /// Short human-readable label displayed in Undo/Redo menus.
    fn label(&self) -> &str;
    /// Applies the forward mutation.
    fn apply(&mut self);
    /// Reverts the mutation.
    fn revert(&mut self);
}

struct Transaction {
    label: String,
    commands: Vec<Box<dyn UndoableCommand>>,
}

impl UndoableCommand for Transaction {
    fn label(&self) -> &str {
        &self.label
    }

    fn apply(&mut self) {
        for cmd in &mut self.commands {
            cmd.apply();
        }
    }

    fn revert(&mut self) {
        for cmd in self.commands.iter_mut().rev() {
            cmd.revert();
        }
    }
}

/// Bounded undo/redo stack with atomic grouped transactions.
pub struct CommandHistory {
    undo_stack: Vec<Box<dyn UndoableCommand>>,
    redo_stack: Vec<Box<dyn UndoableCommand>>,
    active_tx: Option<Transaction>,
    max_depth: usize,
}

impl Default for CommandHistory {
    fn default() -> Self {
        Self::new(128)
    }
}

impl CommandHistory {
    /// Creates a command history retaining at most `max_depth` undo steps (minimum 1).
    #[must_use]
    pub fn new(max_depth: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            active_tx: None,
            max_depth: max_depth.max(1),
        }
    }

    /// Executes `command`, clears the redo stack, and records it for undo.
    pub fn execute(&mut self, mut command: Box<dyn UndoableCommand>) {
        command.apply();
        self.redo_stack.clear();
        if let Some(tx) = &mut self.active_tx {
            tx.commands.push(command);
            return;
        }
        self.push_undo(command);
    }

    fn push_undo(&mut self, command: Box<dyn UndoableCommand>) {
        if self.undo_stack.len() >= self.max_depth {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(command);
    }

    /// Starts grouping subsequent [`Self::execute`] calls into one atomic undo step.
    pub fn begin_transaction(&mut self, label: impl Into<String>) {
        if self.active_tx.is_some() {
            self.commit_transaction();
        }
        self.active_tx = Some(Transaction {
            label: label.into(),
            commands: Vec::new(),
        });
    }

    /// Commits the active transaction as a single undoable step.
    ///
    /// Returns `false` if no transaction was active or it contained no commands.
    pub fn commit_transaction(&mut self) -> bool {
        let Some(tx) = self.active_tx.take() else {
            return false;
        };
        if tx.commands.is_empty() {
            return false;
        }
        self.push_undo(Box::new(tx));
        true
    }

    /// Reverts every command executed in the active transaction in reverse order and discards it.
    pub fn rollback_transaction(&mut self) -> bool {
        let Some(mut tx) = self.active_tx.take() else {
            return false;
        };
        tx.revert();
        true
    }

    /// Undoes the most recent command or transaction, returning its label if performed.
    pub fn undo(&mut self) -> Option<String> {
        let mut cmd = self.undo_stack.pop()?;
        let label = cmd.label().to_string();
        cmd.revert();
        self.redo_stack.push(cmd);
        Some(label)
    }

    /// Re-applies the most recently undone command or transaction, returning its label.
    pub fn redo(&mut self) -> Option<String> {
        let mut cmd = self.redo_stack.pop()?;
        let label = cmd.label().to_string();
        cmd.apply();
        self.undo_stack.push(cmd);
        Some(label)
    }

    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    #[must_use]
    pub fn undo_label(&self) -> Option<&str> {
        self.undo_stack.last().map(|c| c.label())
    }

    #[must_use]
    pub fn redo_label(&self) -> Option<&str> {
        self.redo_stack.last().map(|c| c.label())
    }

    /// Clears all undo/redo entries and cancels any uncommitted transaction.
    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.active_tx = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    struct AddCmd {
        label: String,
        target: Rc<Cell<i32>>,
        delta: i32,
    }

    impl UndoableCommand for AddCmd {
        fn label(&self) -> &str {
            &self.label
        }
        fn apply(&mut self) {
            self.target.set(self.target.get() + self.delta);
        }
        fn revert(&mut self) {
            self.target.set(self.target.get() - self.delta);
        }
    }

    #[test]
    fn execute_undo_redo_and_depth_limit() {
        let val = Rc::new(Cell::new(0));
        let mut history = CommandHistory::new(2);
        for d in [1, 10, 100] {
            history.execute(Box::new(AddCmd {
                label: format!("+{d}"),
                target: Rc::clone(&val),
                delta: d,
            }));
        }
        assert_eq!(val.get(), 111);
        assert_eq!(history.undo_label(), Some("+100"));
        assert_eq!(history.undo(), Some("+100".into()));
        assert_eq!(val.get(), 11);
        assert_eq!(history.undo(), Some("+10".into()));
        assert_eq!(val.get(), 1);
        // Bounded at max_depth=2: "+1" was evicted.
        assert_eq!(history.undo(), None);
        assert_eq!(history.redo_label(), Some("+10"));
        assert_eq!(history.redo(), Some("+10".into()));
        assert_eq!(val.get(), 11);
    }

    #[test]
    fn transactions_commit_atomically_and_roll_back_cleanly() {
        let val = Rc::new(Cell::new(5));
        let mut history = CommandHistory::default();

        history.begin_transaction("Bulk update");
        history.execute(Box::new(AddCmd {
            label: "a".into(),
            target: Rc::clone(&val),
            delta: 3,
        }));
        history.execute(Box::new(AddCmd {
            label: "b".into(),
            target: Rc::clone(&val),
            delta: 7,
        }));
        assert!(history.commit_transaction());
        assert_eq!(val.get(), 15);
        assert_eq!(history.undo(), Some("Bulk update".into()));
        assert_eq!(val.get(), 5);

        history.begin_transaction("Aborted");
        history.execute(Box::new(AddCmd {
            label: "c".into(),
            target: Rc::clone(&val),
            delta: 99,
        }));
        assert_eq!(val.get(), 104);
        assert!(history.rollback_transaction());
        assert_eq!(val.get(), 5);
        assert!(!history.can_undo());
    }
}
