#[derive(Clone, Debug, Default, PartialEq)]
pub struct Boxed {
    pub classes: Vec<String>,
    pub text: String,
    pub children: Vec<Boxed>,
    pub scroll: i32,
    pub content: i32,
    pub viewport: i32,
    pub hovered: bool,
    pub editing: bool,
}

impl Boxed {
    pub fn has_class(&self, class: &str) -> bool {
        self.classes.iter().any(|c| c == class)
    }

    fn max_scroll(&self) -> i32 {
        (self.content - self.viewport).max(0)
    }

    pub fn scroll_by(&mut self, delta: i32) {
        self.scroll = (self.scroll + delta).clamp(0, self.max_scroll());
    }

    pub fn hover(&mut self, over: bool) {
        self.hovered = over;
    }

    pub fn type_text(&mut self, input: &str, max_len: usize) -> bool {
        if !self.editing {
            return false;
        }
        for ch in input.chars() {
            if self.text.chars().count() >= max_len {
                return false;
            }
            self.text.push(ch);
        }
        true
    }

    pub fn backspace(&mut self) {
        if self.editing {
            self.text.pop();
        }
    }

    pub fn count(&self) -> usize {
        1 + self.children.iter().map(Boxed::count).sum::<usize>()
    }
}

pub fn safe_area(width: i32, height: i32, insets: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    let (top, right, bottom, left) = insets;
    (left, top, (width - left - right).max(0), (height - top - bottom).max(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(text: &str) -> Boxed {
        Boxed { classes: vec!["card".to_owned(), "wide".to_owned()], text: text.to_owned(), content: 300, viewport: 100, ..Boxed::default() }
    }

    #[test]
    fn a_styled_box_has_its_classes_and_a_hover_state() {
        let mut b = card("hello");
        assert!(b.has_class("wide") && !b.has_class("narrow"));
        b.hover(true);
        assert!(b.hovered);
        b.hover(false);
        assert!(!b.hovered);
    }

    #[test]
    fn a_scrolling_box_clamps_its_offset_to_its_content() {
        let mut b = card("list");
        b.scroll_by(500);
        assert_eq!(b.scroll, 200);
        b.scroll_by(-900);
        assert_eq!(b.scroll, 0);
        let mut short = Boxed { content: 50, viewport: 100, ..Boxed::default() };
        short.scroll_by(30);
        assert_eq!(short.scroll, 0);
    }

    #[test]
    fn text_input_needs_focus_and_respects_its_limit() {
        let mut b = card("");
        assert!(!b.type_text("abc", 10), "an unfocused box takes no text");
        b.editing = true;
        assert!(b.type_text("abc", 5));
        assert!(!b.type_text("defgh", 5));
        assert_eq!(b.text, "abcde");
        b.backspace();
        assert_eq!(b.text, "abcd");
    }

    #[test]
    fn a_long_list_counts_every_box_and_safe_area_respects_insets() {
        let list = Boxed { children: vec![card("a"), card("b"), Boxed { children: vec![card("c")], ..card("") }], ..Boxed::default() };
        assert_eq!(list.count(), 5);
        assert_eq!(safe_area(800, 600, (20, 10, 30, 40)), (40, 20, 750, 550));
    }
}
