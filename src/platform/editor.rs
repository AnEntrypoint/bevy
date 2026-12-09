use crate::worldfolder::{parse_things, save_thing, SaveError};

#[derive(Debug)]
pub struct Editor {
    text: String,
    undo: Vec<String>,
    redo: Vec<String>,
}

impl Editor {
    pub fn new(text: &str) -> Editor {
        Editor { text: text.to_owned(), undo: Vec::new(), redo: Vec::new() }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set_prop(&mut self, id: &str, key: &str, value: &str) -> Result<(), SaveError> {
        let things = parse_things(&self.text).map_err(SaveError::Parse)?;
        let thing = things.get(id).ok_or_else(|| SaveError::Refused(format!("no thing {id}")))?;
        let mut props = thing.props.clone();
        props.insert(key.to_owned(), value.to_owned());
        let mut block = vec![format!("thing {id}")];
        block.extend(props.iter().map(|(k, v)| format!("  {k} = {v}")));
        block.push("end".to_owned());
        let next = save_thing(&self.text, id, thing.start, &block.join("\n"))?;
        self.undo.push(std::mem::replace(&mut self.text, next));
        self.redo.clear();
        Ok(())
    }

    pub fn undo(&mut self) -> bool {
        match self.undo.pop() {
            Some(prev) => {
                self.redo.push(std::mem::replace(&mut self.text, prev));
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some(next) => {
                self.undo.push(std::mem::replace(&mut self.text, next));
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORLD: &str = "thing door\n  at = 3,4\n  color = red\nend\n\nthing lamp\n  at = 9,9\nend\n";

    #[test]
    fn a_god_mode_edit_changes_one_block_and_leaves_the_rest_untouched() {
        let mut ed = Editor::new(WORLD);
        ed.set_prop("door", "color", "blue").expect("edits");
        let before: Vec<&str> = WORLD.lines().collect();
        let after: Vec<&str> = ed.text().lines().collect();
        assert_eq!(parse_things(ed.text()).unwrap()["door"].props["color"], "blue");
        assert_eq!(before[5..], after[5..], "the lamp block is byte-identical");
    }

    #[test]
    fn undo_restores_the_exact_text_and_redo_reapplies_it() {
        let mut ed = Editor::new(WORLD);
        ed.set_prop("door", "color", "blue").unwrap();
        let edited = ed.text().to_owned();
        assert!(ed.undo());
        assert_eq!(ed.text(), WORLD);
        assert!(ed.redo());
        assert_eq!(ed.text(), edited);
        assert!(!Editor::new(WORLD).undo());
    }

    #[test]
    fn an_edit_to_an_unknown_thing_is_refused_and_leaves_the_text_alone() {
        let mut ed = Editor::new(WORLD);
        assert!(matches!(ed.set_prop("vault", "color", "gold"), Err(SaveError::Refused(_))));
        assert_eq!(ed.text(), WORLD);
    }

    #[test]
    fn a_new_edit_clears_the_redo_history() {
        let mut ed = Editor::new(WORLD);
        ed.set_prop("door", "color", "blue").unwrap();
        ed.undo();
        ed.set_prop("lamp", "at", "1,1").unwrap();
        assert!(!ed.redo());
    }
}
