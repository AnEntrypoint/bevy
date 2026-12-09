use crate::worldfolder::{parse_things, save_thing, SaveError};

#[derive(Debug)]
pub struct Editor {
    text: String,
    undo: Vec<String>,
    redo: Vec<String>,
    clip: Option<String>,
}

impl Editor {
    pub fn new(text: &str) -> Editor {
        Editor { text: text.to_owned(), undo: Vec::new(), redo: Vec::new(), clip: None }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    fn commit(&mut self, next: String) {
        self.undo.push(std::mem::replace(&mut self.text, next));
        self.redo.clear();
    }

    fn block_lines(&self, id: &str) -> Result<(usize, usize, String), SaveError> {
        let things = parse_things(&self.text).map_err(SaveError::Parse)?;
        let thing = things.get(id).ok_or_else(|| SaveError::Refused(format!("no thing {id}")))?;
        let lines: Vec<&str> = self.text.lines().collect();
        Ok((thing.start, thing.end, lines[thing.start..=thing.end].join("\n")))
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
        self.commit(next);
        Ok(())
    }

    pub fn take(&mut self, id: &str) -> Result<(), SaveError> {
        self.set_prop(id, "held", "true")
    }

    pub fn put_down(&mut self, id: &str) -> Result<(), SaveError> {
        self.set_prop(id, "held", "false")
    }

    pub fn move_to(&mut self, id: &str, at: [f32; 3]) -> Result<(), SaveError> {
        self.set_prop(id, "at", &format!("{},{},{}", at[0], at[1], at[2]))
    }

    pub fn turn(&mut self, id: &str, degrees: f32) -> Result<(), SaveError> {
        self.set_prop(id, "rotation", &format!("{degrees}"))
    }

    pub fn size(&mut self, id: &str, scale: f32) -> Result<(), SaveError> {
        if !(0.1..=10.0).contains(&scale) {
            return Err(SaveError::Refused("size out of range".to_owned()));
        }
        self.set_prop(id, "size", &format!("{scale}"))
    }

    pub fn copy(&mut self, id: &str) -> Result<(), SaveError> {
        let (_, _, block) = self.block_lines(id)?;
        self.clip = Some(block);
        Ok(())
    }

    pub fn paste(&mut self, new_id: &str) -> Result<(), SaveError> {
        let block = self.clip.clone().ok_or_else(|| SaveError::Refused("clipboard is empty".to_owned()))?;
        self.append_block(&block, new_id)
    }

    pub fn clone_thing(&mut self, id: &str, new_id: &str) -> Result<(), SaveError> {
        let (_, _, block) = self.block_lines(id)?;
        self.append_block(&block, new_id)
    }

    fn append_block(&mut self, block: &str, new_id: &str) -> Result<(), SaveError> {
        if parse_things(&self.text).map_err(SaveError::Parse)?.contains_key(new_id) {
            return Err(SaveError::Refused(format!("thing {new_id} exists")));
        }
        let mut lines: Vec<String> = block.lines().map(str::to_owned).collect();
        lines[0] = format!("thing {new_id}");
        let mut text = self.text.clone();
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&lines.join("\n"));
        text.push('\n');
        self.commit(text);
        Ok(())
    }

    pub fn cut(&mut self, id: &str) -> Result<(), SaveError> {
        let (_, _, block) = self.block_lines(id)?;
        self.clip = Some(block);
        self.remove(id)
    }

    pub fn remove(&mut self, id: &str) -> Result<(), SaveError> {
        let (start, end, _) = self.block_lines(id)?;
        let lines: Vec<&str> = self.text.lines().collect();
        let mut kept: Vec<&str> = lines[..start].to_vec();
        kept.extend_from_slice(&lines[end + 1..]);
        let mut text = kept.join("\n");
        if self.text.ends_with('\n') && !text.is_empty() {
            text.push('\n');
        }
        self.commit(text);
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

    #[test]
    fn copy_paste_clone_and_cut_make_and_move_blocks_with_undo() {
        let mut ed = Editor::new(WORLD);
        ed.copy("door").unwrap();
        ed.paste("door2").unwrap();
        assert_eq!(parse_things(ed.text()).unwrap()["door2"].props["color"], "red");
        ed.clone_thing("lamp", "lamp2").unwrap();
        assert!(parse_things(ed.text()).unwrap().contains_key("lamp2"));
        ed.cut("lamp").unwrap();
        let after = parse_things(ed.text()).unwrap();
        assert!(!after.contains_key("lamp") && after.contains_key("lamp2"));
        assert!(ed.undo());
        assert!(parse_things(ed.text()).unwrap().contains_key("lamp"));
        assert!(matches!(ed.paste("door2"), Err(SaveError::Refused(_))));
    }

    #[test]
    fn hand_tools_take_move_turn_size_and_remove_with_undo() {
        let mut ed = Editor::new(WORLD);
        ed.take("door").unwrap();
        ed.move_to("door", [1.0, 2.0, 3.0]).unwrap();
        ed.turn("door", 90.0).unwrap();
        ed.size("door", 2.0).unwrap();
        let door = parse_things(ed.text()).unwrap()["door"].props.clone();
        assert_eq!(door["held"], "true");
        assert_eq!(door["at"], "1,2,3");
        assert_eq!(door["rotation"], "90");
        assert_eq!(door["size"], "2");
        assert!(matches!(ed.size("door", 50.0), Err(SaveError::Refused(_))));
        ed.remove("door").unwrap();
        assert!(!parse_things(ed.text()).unwrap().contains_key("door"));
        assert!(ed.undo());
        assert_eq!(parse_things(ed.text()).unwrap()["door"].props["size"], "2");
    }
}
