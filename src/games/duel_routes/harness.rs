use replay::{decode_command_line, Command};
use sim::Sim;

use super::data::TESTDATA_MODULES;

pub const ORDER: [&str; 6] = ["clock", "harvest", "economy_start", "production", "transport", "unit_rules"];

pub struct Tagged {
    pub tick: u32,
    pub module: String,
    pub line: String,
}

pub fn tagged() -> Vec<Tagged> {
    TESTDATA_MODULES
        .lines()
        .map(|row| {
            let mut parts = row.splitn(3, ' ');
            let tick = parts.next().expect("a tick").parse().expect("a tick number");
            let module = parts.next().expect("a module").to_owned();
            let line = parts.next().unwrap_or_default().to_owned();
            Tagged { tick, module, line }
        })
        .collect()
}

pub fn lines(tagged: &[Tagged], tick: u32, module: &str) -> Vec<String> {
    tagged.iter().filter(|t| t.tick == tick && t.module == module).map(|t| t.line.clone()).collect()
}

pub fn apply_before(sim: &mut Sim, tagged: &[Tagged], tick: u32, module: &str) {
    let before: Vec<&str> = ORDER.iter().copied().take_while(|m| *m != module).collect();
    for t in tagged.iter().filter(|t| t.tick == tick && before.contains(&t.module.as_str())) {
        let command: Command = decode_command_line(&t.line).expect("a recorded command decodes");
        command.apply(sim);
    }
}

pub fn encode_all(commands: &[Command]) -> Vec<String> {
    commands.iter().map(Command::encode).collect()
}
