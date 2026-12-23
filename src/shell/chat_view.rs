use bevy::color::Luminance;
use bevy::ecs::message::MessageReader;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;

use super::controls::{refusal_text, Intent};
use super::lobby::Lobby;
use super::match_view::{Intents, LocalSeat, ShellSet};
use super::panels::{PanelState, Span, TextFocus, PANEL_FILL};
use super::plugin::{AppState, GameOut, LOCAL_PEER};
use super::seam::OutEvent;
use crate::games::moba::action::RuleAction;
use crate::games::moba::chat;
use crate::games::moba::hud::INFO_EVENT;
use crate::games::moba::pings::{Note, PING_EVENT};
use crate::games::moba::scoreboard::{Panel, PANEL_CLOSED_EVENT, PANEL_EVENT};
use crate::games::moba::seat_colours::{colour_of, name_of, SEAT_EVENT};

pub const MAX_CHAT_CHARS: usize = 160;
const CHAT_HEADER: usize = 2;
const NOTICES_KEPT: usize = 12;
const REFUSAL_SECONDS: f32 = 2.0;
const LONGEST_SHOWN_FRAME: f32 = 0.25;
const CHAT_SECONDS: f32 = 12.0;
const REFUSED_COLOUR: Color = Color::srgb(1.0, 0.55, 0.45);
const READABLE_CONTRAST: f32 = 4.5;
const LIGHTER_STEP: f32 = 0.01;
pub const PLAIN_COLOUR: Color = Color::srgb(0.93, 0.93, 0.9);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    All,
    Allies,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatLine {
    pub seat: u8,
    pub channel: Channel,
    pub text: String,
}

impl ChatLine {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![self.seat, u8::from(self.channel == Channel::Allies)];
        out.extend_from_slice(self.text.as_bytes());
        out
    }

    pub fn decode(body: &[u8]) -> Result<ChatLine, &'static str> {
        let (&[seat, channel], text) = body.split_first_chunk::<CHAT_HEADER>().ok_or("chat is cut short")?;
        let channel = match channel {
            0 => Channel::All,
            1 => Channel::Allies,
            _ => return Err("chat names an unknown channel"),
        };
        let text = std::str::from_utf8(text).map_err(|_| "chat is not text")?;
        if text.chars().count() > MAX_CHAT_CHARS {
            return Err("chat is too long");
        }
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        if text.trim().is_empty() {
            return Err("chat is empty");
        }
        Ok(ChatLine { seat, channel, text })
    }
}

#[derive(Resource, Default)]
pub struct ChatInbox(pub Vec<ChatLine>);

#[derive(Resource, Default)]
pub struct ChatOutbox(pub Vec<ChatLine>);

pub struct Notice {
    pub spans: Vec<Span>,
    left: f32,
}

#[derive(Resource, Default)]
pub struct Notices {
    pub lines: Vec<Notice>,
    refusal: Option<&'static str>,
}

impl Notices {
    pub fn say(&mut self, spans: Vec<Span>, seconds: f32) {
        self.lines.push(Notice { spans, left: seconds });
        let extra = self.lines.len().saturating_sub(NOTICES_KEPT);
        self.lines.drain(..extra);
    }

    pub fn refuse(&mut self, reason: &str) {
        let text = refusal_text(reason);
        self.tell(text);
    }

    pub fn tell(&mut self, text: &'static str) {
        if self.refusal.replace(text) == Some(text) {
            self.lines.retain(|line| line.spans.first().is_none_or(|span| span.text != text));
        }
        self.say(vec![Span { text: text.to_owned(), colour: REFUSED_COLOUR }], REFUSAL_SECONDS);
    }

    fn age(&mut self, seconds: f32) -> bool {
        let before = self.lines.len();
        let shown = seconds.min(LONGEST_SHOWN_FRAME);
        for line in &mut self.lines {
            line.left -= shown;
        }
        self.lines.retain(|line| line.left > 0.0);
        self.lines.len() != before
    }
}

#[derive(Resource, Default)]
pub struct SeatNames(pub Vec<(u8, u32, String)>);

impl SeatNames {
    pub fn name(&self, seat: u8) -> String {
        self.0.iter().find(|row| row.0 == seat).map_or_else(|| name_of(seat), |row| row.2.clone())
    }

    pub fn colour(&self, seat: u8) -> Color {
        readable(rgb(self.0.iter().find(|row| row.0 == seat).map_or_else(|| colour_of(seat), |row| row.1)))
    }

    fn set(&mut self, seat: u8, colour: u32, name: String) {
        self.0.retain(|row| row.0 != seat);
        self.0.push((seat, colour, name));
    }
}

pub fn rgb(code: u32) -> Color {
    let [_, r, g, b] = code.to_be_bytes();
    Color::srgb_u8(r, g, b)
}

pub(super) fn contrast(text: Color, behind: Color) -> f32 {
    let [text, behind] = [text, behind].map(|colour| colour.to_linear().luminance() + 0.05);
    text.max(behind) / text.min(behind)
}

pub fn readable(colour: Color) -> Color {
    readable_on(colour, PANEL_FILL)
}

pub fn readable_on(colour: Color, behind: Color) -> Color {
    if contrast(colour, behind) >= READABLE_CONTRAST {
        return colour;
    }
    let mut lighter = Hsla::from(colour);
    while contrast(lighter.into(), behind) < READABLE_CONTRAST && lighter.lightness < 1.0 {
        lighter.lightness += LIGHTER_STEP;
    }
    Srgba::from(lighter).into()
}

pub fn coloured(text: &str, base: Color) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    let mut colour = base;
    let mut run = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('|') {
        run.push_str(&rest[..at]);
        let code = &rest[at + 1..];
        let mut next = None;
        if let Some(hex) = code.strip_prefix(['c', 'C']).and_then(|c| c.get(..8)) {
            next = u32::from_str_radix(hex, 16).ok().map(|value| (Some(readable(rgb(value & 0x00ff_ffff))), 9));
        } else if code.starts_with(['r', 'R']) {
            next = Some((Some(base), 1));
        } else if code.starts_with(['n', 'N']) {
            run.push('\n');
            next = Some((None, 1));
        }
        let Some((change, used)) = next else {
            run.push('|');
            rest = code;
            continue;
        };
        if let Some(change) = change.filter(|&change| change != colour) {
            if !run.is_empty() {
                spans.push(Span { text: std::mem::take(&mut run), colour });
            }
            colour = change;
        }
        rest = &code[used..];
    }
    run.push_str(rest);
    if !run.is_empty() || spans.is_empty() {
        spans.push(Span { text: run, colour });
    }
    spans
}

pub fn parse_command(text: &str) -> Option<RuleAction> {
    text.starts_with('-').then(|| chat::action_of(text)).flatten()
}

pub struct ChatViewPlugin;

impl Plugin for ChatViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Notices>()
            .init_resource::<SeatNames>()
            .add_systems(Update, typed_text.before(ShellSet::Watch))
            .add_systems(Update, (read_events, read_chat, age_notices).chain().after(super::draft::drive_draft).after(ShellSet::Apply).before(ShellSet::Draw));
    }
}

fn typed_text(
    mut typed: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    seat: Res<LocalSeat>,
    mut panels: ResMut<PanelState>,
    mut intents: ResMut<Intents>,
    mut outbox: ResMut<ChatOutbox>,
    mut notices: ResMut<Notices>,
    (state, mut lobby): (Res<State<AppState>>, ResMut<Lobby>),
) {
    for event in typed.read() {
        if !event.state.is_pressed() {
            continue;
        }
        let Some(focus) = panels.focus else {
            if event.logical_key == Key::Enter && !event.repeat {
                let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
                panels.focus = Some(TextFocus::Chat(if shift { Channel::All } else { Channel::Allies }));
                panels.draft.clear();
            }
            continue;
        };
        match &event.logical_key {
            Key::Enter => {
                if let TextFocus::Chat(channel) = focus {
                    let line = std::mem::take(&mut panels.draft);
                    let text = line.trim();
                    if *state.get() == AppState::Lobby {
                        if let Some(why) = Some(text).filter(|text| !text.is_empty()).and_then(|text| lobby.typed(LOCAL_PEER, text).err()) {
                            notices.tell(why);
                        }
                    } else if let Some(action) = parse_command(text) {
                        intents.0.push(Intent::Rule(action));
                    } else if !text.is_empty() {
                        outbox.0.push(ChatLine { seat: seat.0, channel, text: text.to_owned() });
                    }
                }
                panels.focus = None;
            }
            Key::Escape => {
                panels.focus = None;
                panels.draft.clear();
            }
            Key::Backspace => {
                panels.field(focus).pop();
            }
            _ => {
                let field = panels.field(focus);
                let room = MAX_CHAT_CHARS.saturating_sub(field.chars().count());
                field.extend(event.text.iter().flat_map(|text| text.chars()).filter(|c| !c.is_control()).take(room));
            }
        }
    }
}

fn read_events(mut events: MessageReader<GameOut>, seat: Res<LocalSeat>, mut notices: ResMut<Notices>, mut names: ResMut<SeatNames>, mut panels: ResMut<PanelState>) {
    for GameOut(event) in events.read() {
        match event {
            OutEvent::Message { to, text, seconds } if to.is_none_or(|to| to == seat.0) => {
                notices.say(coloured(text, PLAIN_COLOUR), *seconds as f32);
            }
            OutEvent::Event { name, player, x, y, text } if player.is_none_or(|to| to == seat.0) => match name.as_str() {
                "feedback" => notices.refuse(text),
                "commend_refused" => notices.tell(super::panels::commend_refusal(text)),
                SEAT_EVENT => names.set(*x as u8, *y as u32, text.clone()),
                INFO_EVENT => {
                    if let Some(panel) = Panel::decode(text) {
                        panels.info.take(&panel);
                    }
                }
                PANEL_EVENT => {
                    if let Some(panel) = Panel::decode(text) {
                        panels.shown.insert(panel.id.clone(), panel);
                    }
                }
                PANEL_CLOSED_EVENT => {
                    panels.shown.remove(text);
                }
                PING_EVENT => {
                    if let Some(note) = Note::decode(text).filter(|note| !note.text.is_empty()) {
                        notices.say(coloured(&note.text, PLAIN_COLOUR), note.seconds as f32);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
}

fn read_chat(mut inbox: ResMut<ChatInbox>, names: Res<SeatNames>, mut notices: ResMut<Notices>) {
    if inbox.0.is_empty() {
        return;
    }
    for line in inbox.0.drain(..) {
        let channel = if line.channel == Channel::All { "[All] " } else { "[Allies] " };
        let mut spans = vec![
            Span { text: channel.to_owned(), colour: PLAIN_COLOUR },
            Span { text: format!("{}: ", names.name(line.seat)), colour: names.colour(line.seat) },
        ];
        spans.extend(coloured(&line.text, PLAIN_COLOUR));
        notices.say(spans, CHAT_SECONDS);
    }
}

fn age_notices(time: Res<Time>, mut notices: ResMut<Notices>) {
    if notices.lines.is_empty() {
        return;
    }
    if notices.bypass_change_detection().age(time.delta_secs()) {
        notices.set_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::action::ChatCommand;

    #[test]
    fn a_chat_line_reads_back_and_bad_ones_are_refused() {
        let line = ChatLine { seat: 4, channel: Channel::Allies, text: "miss top".to_owned() };
        assert_eq!(ChatLine::decode(&line.encode()), Ok(line));
        assert!(ChatLine::decode(&[1]).is_err());
        assert!(ChatLine::decode(&[1, 7, b'a']).is_err());
        assert!(ChatLine::decode(&[1, 0, b' ']).is_err());
        assert!(ChatLine::decode(&[1, 0, 0xff]).is_err());
        let long = ChatLine { seat: 1, channel: Channel::All, text: "a".repeat(MAX_CHAT_CHARS + 1) };
        assert!(ChatLine::decode(&long.encode()).is_err());
    }

    #[test]
    fn colour_codes_split_the_text_and_never_show() {
        let spans = coloured("|c00ff0303Red|r and plain|nnext", PLAIN_COLOUR);
        assert_eq!(spans.len(), 2);
        assert_eq!((spans[0].text.as_str(), spans[0].colour), ("Red", rgb(0xff0303)));
        assert_eq!((spans[1].text.as_str(), spans[1].colour), (" and plain\nnext", PLAIN_COLOUR));
        assert_eq!(coloured("a | b", PLAIN_COLOUR)[0].text, "a | b");
        assert_eq!(coloured("|cé", PLAIN_COLOUR)[0].text, "|cé");
    }

    #[test]
    fn every_seat_and_every_shout_reads_on_a_dark_panel_in_its_own_hue() {
        let shouts = [0x400080, 0x0000ff, 0x004000, 0x808000, 0x652dc1, 0x067a06];
        for code in (0..10).map(colour_of).chain(shouts) {
            let (own, shown) = (rgb(code), readable(rgb(code)));
            assert!(contrast(shown, PANEL_FILL) >= 4.5, "{code:06x} has a contrast of {}", contrast(shown, PANEL_FILL));
            let turned = (Hsla::from(own).hue - Hsla::from(shown).hue).abs();
            assert!(turned.min(360.0 - turned) < 2.0, "{code:06x} turned {turned} degrees");
        }
        assert!(contrast(rgb(colour_of(4)), PANEL_FILL) < 2.0 && contrast(rgb(colour_of(9)), PANEL_FILL) < 2.0, "the raw colours of players 5 and 10 do not read");
        let seats: Vec<Srgba> = (0..10).map(|seat| SeatNames::default().colour(seat).to_srgba()).collect();
        for (at, one) in seats.iter().enumerate() {
            for (other, two) in seats.iter().enumerate().skip(at + 1) {
                let apart = Vec3::new(one.red - two.red, one.green - two.green, one.blue - two.blue).length();
                assert!(apart > 0.2, "players {} and {} look alike", at + 1, other + 1);
            }
        }
        let spans = coloured("|c00400080dominating|r!", PLAIN_COLOUR);
        assert!(contrast(spans[0].colour, PANEL_FILL) >= 4.5);
    }

    #[test]
    fn only_a_dash_word_is_a_command() {
        assert!(matches!(parse_command("-ma"), Some(RuleAction::Chat(ChatCommand::Matchup))));
        assert!(matches!(parse_command("-bottle"), Some(RuleAction::Setting { .. })));
        assert!(parse_command("ma").is_none());
        assert!(parse_command("-nothing").is_none());
    }

    #[test]
    fn a_repeated_refusal_shows_once_and_notices_run_out() {
        let mut notices = Notices::default();
        notices.refuse("mana");
        notices.refuse("mana");
        assert_eq!(notices.lines.len(), 1);
        notices.refuse("range");
        assert_eq!(notices.lines.len(), 2);
        assert!(!notices.age(60.0), "one long frame took a line away before anyone saw it");
        assert!((0..(REFUSAL_SECONDS / LONGEST_SHOWN_FRAME) as usize).any(|_| notices.age(LONGEST_SHOWN_FRAME)));
        assert!(notices.lines.is_empty());
    }
}
