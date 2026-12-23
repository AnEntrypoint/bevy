use std::collections::HashMap;

pub const ROW_BITS: u32 = 17;
pub const ROWS: u32 = 1 << ROW_BITS;
pub const ROW_MASK: u32 = ROWS - 1;
pub const CELL: f64 = 8.0;
pub const BLOCK_BITS: u32 = 6;
pub const PROPS: usize = 1024;

pub mod side {
    use super::{PROPS, ROWS};

    pub const HIGH: usize = 0;
    pub const QUEUED: usize = 1;
    pub const NUMBERS: usize = 8;
    pub const NAMES: usize = 72;
    pub const NAMES_MOST: usize = 64;
    pub const VERSIONS: usize = NAMES + NAMES_MOST;
    pub const LISTED: usize = VERSIONS + PROPS;
    pub const STIRRED: usize = LISTED + PROPS / 32;
    pub const QUEUE: usize = STIRRED + ROWS as usize / 32;
    pub const FOUND: usize = QUEUE + ROWS as usize;
    pub const WORDS: usize = FOUND + ROWS as usize;
}

pub mod mark {
    pub const PHYSICS: u8 = 1;
    pub const SYNC: u8 = 2;
    pub const DRAW: u8 = 4;
    pub const SPARE: u8 = 8;
    pub const TOLD: u8 = 128;
    pub const EVERY: u8 = 63;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    F32,
    U32,
    I32,
    U8,
    U16,
    I8,
    I16,
    Bool,
    Flag,
    Enum,
    Text,
    Time,
    Since,
    Key,
    Player,
    Thing,
    Vec2,
    Vec3,
    Vec4,
    Quat,
    Position,
    Rotation,
    Color,
}

const KINDS: [Kind; 23] = [
    Kind::F32,
    Kind::U32,
    Kind::I32,
    Kind::U8,
    Kind::U16,
    Kind::I8,
    Kind::I16,
    Kind::Bool,
    Kind::Flag,
    Kind::Enum,
    Kind::Text,
    Kind::Time,
    Kind::Since,
    Kind::Key,
    Kind::Player,
    Kind::Thing,
    Kind::Vec2,
    Kind::Vec3,
    Kind::Vec4,
    Kind::Quat,
    Kind::Position,
    Kind::Rotation,
    Kind::Color,
];

impl Kind {
    pub fn of(number: u32) -> Option<Kind> {
        KINDS.get(number as usize).copied()
    }

    pub fn number(self) -> u32 {
        self as u32
    }

    pub fn words(self) -> u32 {
        match self {
            Kind::Vec2 => 2,
            Kind::Vec3 | Kind::Color | Kind::Time | Kind::Since => 3,
            Kind::Vec4 | Kind::Quat => 4,
            Kind::Position => 8,
            Kind::Rotation => 7,
            _ => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Many {
    One,
    Fixed(u32),
    Growing,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub name: String,
    pub kind: Kind,
    pub offset: u32,
    pub words: u32,
    pub many: Many,
}

#[derive(Clone, Debug)]
pub struct Prop {
    pub name: String,
    pub table: u32,
    pub shift: u32,
    pub stride: u32,
    pub head: u32,
    pub marks: u32,
    pub local: bool,
    pub fields: Vec<Field>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PropId(pub u32);

#[derive(Default, Debug)]
pub struct Layout {
    pub handles: u32,
    pub lists: u32,
    pub props: Vec<Prop>,
    pub names: HashMap<String, PropId>,
}

impl Layout {
    pub fn read(words: &[u32], names: &str) -> Option<Layout> {
        let mut words = words.iter().copied();
        let mut names = names.split('\n');
        let mut layout = Layout { handles: words.next()?, lists: words.next()?, ..Layout::default() };
        let count = words.next()?;
        for id in 0..count {
            let name = names.next()?.to_owned();
            let mut prop = Prop {
                name: name.clone(),
                table: words.next()?,
                shift: words.next()?,
                stride: words.next()?,
                head: words.next()?,
                marks: words.next()?,
                local: words.next()? != 0,
                fields: Vec::new(),
            };
            for _ in 0..words.next()? {
                let kind = Kind::of(words.next()?)?;
                let offset = words.next()?;
                let size = words.next()?;
                let many = match words.next()? {
                    0 => Many::One,
                    u32::MAX => Many::Growing,
                    n => Many::Fixed(n),
                };
                prop.fields.push(Field { name: names.next()?.to_owned(), kind, offset, words: size, many });
            }
            layout.names.insert(name, PropId(id));
            layout.props.push(prop);
        }
        Some(layout)
    }

    pub fn prop(&self, name: &str) -> Option<PropId> {
        self.names.get(name).copied()
    }
}
