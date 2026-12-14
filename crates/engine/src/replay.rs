pub const HEADER: &str = "oscraft-replay 3";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub image: String,
    pub max_units: usize,
    pub init: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub tick: u32,
    pub tokens: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recording {
    pub header: Header,
    pub commands: Vec<Command>,
    pub checks: Vec<(u32, u64)>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ReplayError {
    Header(String),
    Line(usize, String),
    Refused { tick: u32, code: String },
    Start { expected: u64, actual: u64 },
    Check { tick: u32, expected: u64, actual: u64 },
}

impl Recording {
    pub fn parse(text: &str) -> Result<Recording, ReplayError> {
        let mut lines = text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty());
        match lines.next() {
            Some((_, l)) if l.trim() == HEADER => {}
            _ => return Err(ReplayError::Header(format!("the first line must be {HEADER}"))),
        }
        let mut image = None;
        let mut max_units = None;
        let mut init = None;
        let mut commands = Vec::new();
        let mut checks = Vec::new();
        for (n, line) in lines {
            let line_no = n + 1;
            let tokens: Vec<&str> = line.split_whitespace().collect();
            let bad = || ReplayError::Line(line_no, line.to_owned());
            match tokens.first().copied() {
                Some("image") if tokens.len() == 2 && commands.is_empty() => image = Some(tokens[1].to_owned()),
                Some("max_units") if tokens.len() == 2 && commands.is_empty() => max_units = Some(tokens[1].parse::<usize>().map_err(|_| bad())?),
                Some("init") if tokens.len() == 2 && commands.is_empty() => init = Some(u64::from_str_radix(tokens[1], 16).map_err(|_| bad())?),
                Some("chk") if tokens.len() == 3 => {
                    let tick = tokens[1].parse::<u32>().map_err(|_| bad())?;
                    let hash = u64::from_str_radix(tokens[2], 16).map_err(|_| bad())?;
                    if checks.last().is_some_and(|&(t, _)| t >= tick) {
                        return Err(bad());
                    }
                    checks.push((tick, hash));
                }
                Some(_) if tokens.len() >= 2 => {
                    let tick = tokens[0].parse::<u32>().map_err(|_| bad())?;
                    if commands.last().is_some_and(|c: &Command| c.tick > tick) {
                        return Err(bad());
                    }
                    commands.push(Command { tick, tokens: tokens[1..].iter().map(|t| (*t).to_owned()).collect() });
                }
                _ => return Err(bad()),
            }
        }
        let header = Header {
            image: image.ok_or_else(|| ReplayError::Header("no image line".to_owned()))?,
            max_units: max_units.ok_or_else(|| ReplayError::Header("no max_units line".to_owned()))?,
            init: init.ok_or_else(|| ReplayError::Header("no init line".to_owned()))?,
        };
        Ok(Recording { header, commands, checks })
    }

    pub fn render(&self) -> String {
        let mut out = format!("{HEADER}\nimage {}\nmax_units {}\ninit {:016x}\n", self.header.image, self.header.max_units, self.header.init);
        let mut ci = 0;
        let mut ki = 0;
        loop {
            let next_cmd = self.commands.get(ci).map(|c| c.tick);
            let next_chk = self.checks.get(ki).map(|c| c.0);
            match (next_cmd, next_chk) {
                (None, None) => break,
                (Some(c), Some(k)) if c < k => {
                    out.push_str(&format!("{} {}\n", c, self.commands[ci].tokens.join(" ")));
                    ci += 1;
                }
                (Some(_), None) => {
                    let c = self.commands[ci].tick;
                    out.push_str(&format!("{} {}\n", c, self.commands[ci].tokens.join(" ")));
                    ci += 1;
                }
                _ => {
                    let (t, h) = self.checks[ki];
                    out.push_str(&format!("chk {t} {h:016x}\n"));
                    ki += 1;
                }
            }
        }
        out
    }
}

#[derive(Default)]
pub struct Recorder {
    header: Option<Header>,
    commands: Vec<Command>,
    checks: Vec<(u32, u64)>,
}

impl Recorder {
    pub fn start(image: &str, max_units: usize, init: u64) -> Self {
        Self { header: Some(Header { image: image.to_owned(), max_units, init }), commands: Vec::new(), checks: Vec::new() }
    }

    pub fn command(&mut self, tick: u32, tokens: &[&str]) {
        self.commands.push(Command { tick, tokens: tokens.iter().map(|t| (*t).to_owned()).collect() });
    }

    pub fn check(&mut self, tick: u32, hash: u64) {
        self.checks.push((tick, hash));
    }

    pub fn finish(self) -> Option<Recording> {
        Some(Recording { header: self.header?, commands: self.commands, checks: self.checks })
    }
}

pub trait Replayable {
    fn tick(&self) -> u32;
    fn apply(&mut self, tokens: &[String]) -> Result<(), String>;
    fn advance(&mut self);
    fn hash(&self) -> u64;
}

pub fn play(rec: &Recording, sim: &mut dyn Replayable) -> Result<(), ReplayError> {
    if sim.tick() != 0 || sim.hash() != rec.header.init {
        return Err(ReplayError::Start { expected: rec.header.init, actual: sim.hash() });
    }
    let last = rec.checks.last().map(|c| c.0).unwrap_or(0).max(rec.commands.last().map(|c| c.tick).unwrap_or(0));
    let mut ci = 0;
    let mut ki = 0;
    while sim.tick() < last {
        let t = sim.tick();
        while ci < rec.commands.len() && rec.commands[ci].tick == t {
            let c = &rec.commands[ci];
            sim.apply(&c.tokens).map_err(|code| ReplayError::Refused { tick: t, code })?;
            ci += 1;
        }
        sim.advance();
        let now = sim.tick();
        while ki < rec.checks.len() && rec.checks[ki].0 <= now {
            let (ct, expected) = rec.checks[ki];
            ki += 1;
            if ct == now {
                let actual = sim.hash();
                if actual != expected {
                    return Err(ReplayError::Check { tick: now, expected, actual });
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod committed_recordings {
    use super::Recording;

    const DUEL: &str = include_str!("../../../testdata/duel-routes/duel-routes.replay");
    const PRODUCTION: &str = include_str!("../../../testdata/production-routes/production-routes-mod.replay");
    const STRESS: &str = include_str!("../../../testdata/stress-routes/stress-routes.replay");

    #[test]
    fn the_committed_recordings_parse_with_commands_and_checkpoints() {
        for text in [DUEL, PRODUCTION, STRESS] {
            let recording = Recording::parse(text).expect("the committed recording parses");
            assert!(!recording.commands.is_empty());
            assert!(!recording.checks.is_empty());
        }
    }

    #[test]
    fn the_committed_recordings_render_back_to_their_bytes() {
        for text in [DUEL, PRODUCTION, STRESS] {
            let recording = Recording::parse(text).expect("the committed recording parses");
            assert_eq!(recording.render(), text);
        }
    }
}
