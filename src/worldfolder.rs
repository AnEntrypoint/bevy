use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thing {
    pub id: String,
    pub start: usize,
    pub end: usize,
    pub props: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorldError {
    Malformed { line: usize, text: String },
    Duplicate(String),
    Unclosed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveError {
    Refused(String),
    Moved { now: usize },
    Parse(WorldError),
}

pub fn parse_things(text: &str) -> Result<BTreeMap<String, Thing>, WorldError> {
    let mut things = BTreeMap::new();
    let mut open: Option<Thing> = None;
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(id) = line.strip_prefix("thing ") {
            if open.is_some() {
                return Err(WorldError::Unclosed(open.take().map(|t| t.id).unwrap_or_default()));
            }
            let id = id.trim().to_owned();
            if things.contains_key(&id) {
                return Err(WorldError::Duplicate(id));
            }
            open = Some(Thing { id, start: i, end: i, props: BTreeMap::new() });
        } else if line == "end" {
            match open.take() {
                Some(mut t) => {
                    t.end = i;
                    things.insert(t.id.clone(), t);
                }
                None => return Err(WorldError::Malformed { line: i, text: raw.to_owned() }),
            }
        } else {
            let Some(t) = open.as_mut() else { return Err(WorldError::Malformed { line: i, text: raw.to_owned() }) };
            let Some((k, v)) = line.split_once('=') else { return Err(WorldError::Malformed { line: i, text: raw.to_owned() }) };
            t.props.insert(k.trim().to_owned(), v.trim().to_owned());
        }
    }
    if let Some(t) = open {
        return Err(WorldError::Unclosed(t.id));
    }
    Ok(things)
}

pub fn save_thing(text: &str, id: &str, expected_start: usize, block: &str) -> Result<String, SaveError> {
    let things = parse_things(text).map_err(SaveError::Parse)?;
    let thing = things.get(id).ok_or_else(|| SaveError::Refused(format!("no thing {id}")))?;
    if thing.start != expected_start {
        return Err(SaveError::Moved { now: thing.start });
    }
    let parsed = parse_things(block).map_err(SaveError::Parse)?;
    if parsed.len() != 1 || !parsed.contains_key(id) {
        return Err(SaveError::Refused(format!("block does not hold exactly thing {id}")));
    }
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<&str> = lines[..thing.start].to_vec();
    out.extend(block.lines());
    out.extend_from_slice(&lines[thing.end + 1..]);
    let mut joined = out.join("\n");
    if text.ends_with('\n') {
        joined.push('\n');
    }
    Ok(joined)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoomError {
    Full { max: usize },
    NotJoined(String),
}

#[derive(Clone, Debug)]
pub struct Room {
    pub text: String,
    initial: String,
    pub max_players: usize,
    pub players: Vec<String>,
    pub ticks: u64,
}

impl Room {
    pub fn new(text: &str, max_players: usize) -> Room {
        Room { text: text.to_owned(), initial: text.to_owned(), max_players, players: Vec::new(), ticks: 0 }
    }

    pub fn solo(text: &str) -> Room {
        Room::new(text, 1)
    }

    pub fn join(&mut self, player: &str) -> Result<(), RoomError> {
        if self.players.iter().any(|p| p == player) {
            return Ok(());
        }
        if self.players.len() >= self.max_players {
            return Err(RoomError::Full { max: self.max_players });
        }
        self.players.push(player.to_owned());
        Ok(())
    }

    pub fn tick(&mut self) {
        self.ticks += 1;
    }

    pub fn save(&mut self, player: &str, id: &str, expected_start: usize, block: &str) -> Result<(), SaveError> {
        if !self.players.iter().any(|p| p == player) {
            return Err(SaveError::Refused(format!("{player} has not joined")));
        }
        self.text = save_thing(&self.text, id, expected_start, block)?;
        Ok(())
    }

    pub fn reset(&mut self) {
        self.text = self.initial.clone();
        self.ticks = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORLD: &str = "# demo world\nthing door\n  at = 3,4\n  color = red\nend\n\nthing lamp\n  at = 9,9\n  color = white\nend\n";

    #[test]
    fn a_world_folder_loads_its_things_with_their_properties() {
        let things = parse_things(WORLD).expect("parses");
        assert_eq!(things.len(), 2);
        assert_eq!(things["door"].props["color"], "red");
        assert_eq!(things["lamp"].props["at"], "9,9");
        assert_eq!((things["lamp"].start, things["lamp"].end), (6, 9));
    }

    #[test]
    fn a_save_edits_one_block_and_leaves_every_other_line_as_it_was() {
        let block = "thing door\n  at = 3,4\n  color = blue\nend";
        let saved = save_thing(WORLD, "door", 1, block).expect("saves");
        assert_eq!(parse_things(&saved).unwrap()["door"].props["color"], "blue");
        let before: Vec<&str> = WORLD.lines().collect();
        let after: Vec<&str> = saved.lines().collect();
        assert_eq!(before[6..], after[6..], "the lamp block is byte-identical");
        assert_eq!(before[0], after[0]);
    }

    #[test]
    fn a_second_player_sees_the_shared_state_a_first_player_saved() {
        let mut room = Room::new(WORLD, 4);
        room.join("ana").unwrap();
        room.join("ben").unwrap();
        room.save("ana", "door", 1, "thing door\n  at = 3,4\n  color = green\nend").expect("saves");
        assert_eq!(parse_things(&room.text).unwrap()["door"].props["color"], "green");
    }

    #[test]
    fn a_live_save_does_not_restart_the_room_and_a_moved_or_unknown_block_is_refused() {
        let mut room = Room::new(WORLD, 4);
        room.join("ana").unwrap();
        room.tick();
        room.tick();
        room.save("ana", "lamp", 6, "thing lamp\n  at = 9,9\n  color = amber\nend").expect("saves");
        assert_eq!(room.ticks, 2, "the room keeps its tick");
        assert_eq!(room.players, vec!["ana".to_owned()], "the room keeps its players");
        assert_eq!(room.save("ana", "lamp", 1, "thing lamp\nend"), Err(SaveError::Moved { now: 6 }));
        assert!(matches!(room.save("ana", "vault", 0, "thing vault\nend"), Err(SaveError::Refused(_))));
        assert!(matches!(room.save("ben", "lamp", 6, "thing lamp\nend"), Err(SaveError::Refused(_))));
    }

    #[test]
    fn a_room_limits_its_players_and_solo_is_one_player() {
        let mut room = Room::new(WORLD, 2);
        room.join("ana").unwrap();
        room.join("ben").unwrap();
        assert_eq!(room.join("cy"), Err(RoomError::Full { max: 2 }));
        let mut solo = Room::solo(WORLD);
        solo.join("ana").unwrap();
        assert_eq!(solo.join("ben"), Err(RoomError::Full { max: 1 }));
        room.tick();
        room.reset();
        assert_eq!(room.ticks, 0);
        assert_eq!(room.text, WORLD);
    }
}
