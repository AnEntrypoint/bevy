use std::collections::BTreeMap;

use super::commend::View;
use super::match_stats::{self, grade_of, per_minute, Entry, Series, PLAY_STYLE};
use super::scoreboard::Panel;

pub const REPORT: &str = "post_report";
const LIST: &str = ",";
const PERCENT_MAX: i64 = 100;
const MVP_ROWS: usize = 3;
const NOT_TRACKED: &str = "not tracked";
const NO_PICK: &str = "Click a hero to compare them with one of the other side.";
const NO_ITEMS: &str = "none";
const NO_SAMPLES: &str = "No full minute yet.";
const GRAPHS_NOTE: &str = "One bar per minute of the match, the last for the minute it ended in. Each graph is scaled to its highest value. The history keeps the first 60 minutes.";
const MVP_FORMULA: &str = "MVP is the highest match rating: weighted counters, each scaled to the best hero this match.";
const COMMEND_USED: &str = "You have already commended a player this match";
const NUMBERS: usize = 17;
const FIELDS: usize = NUMBERS + 8;

pub const TEAM_VIEW: &str = "Team totals";
pub const BUTTONS: [&str; 4] = ["Save Replay", "Play Again", "New Game", "Close"];
pub const WIN_COLUMNS: [&str; 14] = ["Hero", "K", "D", "A", "LH", "DN", "Gold", "XP", "DMG", "Taken", "Heal", "Items", "Rating", "Grade"];
const NAME_COLUMNS: usize = 2;

const STYLES: [(&str, &str, &str); 4] = [
    ("supporting", "Supporting", "Assists per minute, % of the best hero this match"),
    ("pushing", "Pushing", "Damage dealt to enemy structures per minute, % of the best hero this match"),
    ("fighting", "Fighting", "Damage dealt per minute, % of the best hero this match"),
    ("farming", "Farming", "Last hits per minute, % of the best hero this match"),
];
const GRAPHS: [&str; 4] = ["Gold over time", "Seconds with a buff per minute", "XP per minute", "Kills per minute"];
const BUFF_GRAPH: usize = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Overview,
    Scoreboard,
    Graphs,
    Mvp,
}

pub const TABS: [(Tab, &str); 4] = [(Tab::Overview, "Overview"), (Tab::Scoreboard, "Scoreboard"), (Tab::Graphs, "Graphs"), (Tab::Mvp, "MVP")];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub tab: Tab,
    pub team: bool,
    pub picks: BTreeMap<i64, u8>,
}

impl Choice {
    pub fn pick_hero(&mut self, side: i64, player: u8) {
        self.picks.insert(side, player);
        self.team = false;
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub entry: Entry,
    pub graphs: [Vec<i64>; 4],
    pub commended: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub viewer: u8,
    pub winner: i64,
    pub seconds: i64,
    pub given: Option<u8>,
    pub lines: Vec<Line>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    Muted,
    Strong,
    Accent,
    Me,
    Team(i64),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    pub text: String,
    pub tone: Tone,
    pub percent: Option<i64>,
    pub tip: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Commend {
    Own,
    Open,
    Given,
    Used,
}

impl Commend {
    pub fn tip(self, name: &str) -> String {
        match self {
            Commend::Own => String::new(),
            Commend::Open => format!("Commend {name}"),
            Commend::Given => format!("Commended {name}"),
            Commend::Used => COMMEND_USED.to_owned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Portrait {
    pub player: u8,
    pub side: i64,
    pub name: String,
    pub received: i64,
    pub commend: Commend,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Section {
    Text(Cell),
    Portraits { side: i64, title: String, heroes: Vec<Portrait> },
    Grid { columns: usize, first: usize, cells: Vec<Cell> },
    Graph { title: &'static str, series: [(String, i64, Vec<i64>); 2], peak: i64 },
    TeamViewButton,
}

pub fn team_name(side: i64) -> String {
    match side {
        0 => "The Sentinel".to_owned(),
        1 => "The Scourge".to_owned(),
        other => format!("Team {}", other + 1),
    }
}

fn clock(seconds: i64) -> String {
    format!("{}:{:02}", seconds.div_euclid(60), seconds.rem_euclid(60))
}

fn numbers(values: &[i64]) -> String {
    values.iter().map(i64::to_string).collect::<Vec<_>>().join(LIST)
}

fn read_numbers(text: &str) -> Vec<i64> {
    text.split(LIST).filter_map(|n| n.parse().ok()).collect()
}

fn encode_line(line: &Line) -> Vec<String> {
    let e = &line.entry;
    let shown: [i64; NUMBERS] = [
        i64::from(e.player),
        e.team,
        e.kills,
        e.deaths,
        e.assists,
        e.last_hits,
        e.denies,
        e.gold,
        e.experience,
        e.damage_dealt,
        e.damage_taken,
        e.structure_damage,
        e.healing,
        e.items,
        e.level,
        e.points,
        e.rating,
    ];
    let mut out: Vec<String> = shown.iter().map(i64::to_string).collect();
    out.push(line.commended.to_string());
    out.push(e.name.clone());
    out.push(e.item_names.join(LIST));
    out.push(numbers(&e.style.iter().map(|s| s.1).collect::<Vec<_>>()));
    out.extend(line.graphs.iter().map(|values| numbers(values)));
    out
}

fn decode_line(rank: usize, cells: &[String]) -> Option<Line> {
    if cells.len() != FIELDS {
        return None;
    }
    let shown: Vec<i64> = cells[..=NUMBERS].iter().map(|n| n.parse().ok()).collect::<Option<_>>()?;
    let [player, team, kills, deaths, assists, last_hits, denies, gold, experience, damage_dealt, damage_taken, structure_damage, healing, items, level, points, rating, commended] =
        <[i64; NUMBERS + 1]>::try_from(shown).ok()?;
    let text = &cells[NUMBERS + 1..];
    let entry = Entry {
        player: u8::try_from(player).ok()?,
        team,
        name: text[0].clone(),
        kills,
        deaths,
        assists,
        last_hits,
        denies,
        gold,
        experience,
        damage_dealt,
        damage_taken,
        structure_damage,
        healing,
        items,
        item_names: text[1].split(LIST).filter(|name| !name.is_empty()).map(str::to_owned).collect(),
        level,
        points,
        rating,
        grade: grade_of(rating),
        rank,
        style: PLAY_STYLE.iter().map(|s| s.0).zip(read_numbers(&text[2])).collect(),
    };
    Some(Line { entry, graphs: [3, 4, 5, 6].map(|at| read_numbers(&text[at])), commended })
}

impl Report {
    pub fn collect(stats: &match_stats::State, viewer: u8, winner: i64, commend: &View) -> Report {
        let lines = stats
            .ranked
            .iter()
            .flatten()
            .map(|entry| Line {
                entry: entry.clone(),
                graphs: [
                    stats.minute_levels(entry.player, Series::Gold),
                    stats.minute_rates(entry.player, Series::Buffed),
                    stats.minute_rates(entry.player, Series::Experience),
                    stats.minute_rates(entry.player, Series::Kills),
                ],
                commended: commend.received.get(&entry.player).copied().unwrap_or(0),
            })
            .collect();
        Report { viewer, winner, seconds: stats.seconds.unwrap_or(0), given: commend.given, lines }
    }

    pub fn encode(&self) -> Panel {
        Panel {
            id: REPORT.to_owned(),
            title: format!("{} {}", team_name(self.winner), "wins"),
            text: numbers(&[i64::from(self.viewer), self.winner, self.seconds, self.given.map_or(-1, i64::from)]),
            columns: Vec::new(),
            rows: self.lines.iter().map(encode_line).collect(),
        }
    }

    pub fn decode(panel: &Panel) -> Option<Report> {
        if panel.id != REPORT {
            return None;
        }
        let [viewer, winner, seconds, given] = <[i64; 4]>::try_from(read_numbers(&panel.text)).ok()?;
        let lines = panel.rows.iter().enumerate().map(|(at, cells)| decode_line(at + 1, cells)).collect::<Option<Vec<_>>>()?;
        Some(Report { viewer: u8::try_from(viewer).ok()?, winner, seconds, given: u8::try_from(given).ok(), lines })
    }

    fn sides(&self) -> Vec<i64> {
        let mut out: Vec<i64> = self.lines.iter().map(|l| l.entry.team).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    fn members(&self, side: i64) -> impl Iterator<Item = &Line> {
        self.lines.iter().filter(move |l| l.entry.team == side)
    }

    fn compared(&self, choice: &Choice, side: i64) -> Option<&Line> {
        if let Some(player) = choice.picks.get(&side) {
            return self.lines.iter().find(|l| l.entry.player == *player);
        }
        self.members(side).find(|l| l.entry.player == self.viewer).or_else(|| self.members(side).next())
    }

    fn pair(&self, choice: &Choice) -> Option<(&Line, &Line)> {
        let sides = self.sides();
        Some((self.compared(choice, *sides.first()?)?, self.compared(choice, *sides.get(1)?)?))
    }

    fn commend_of(&self, player: u8) -> Commend {
        match self.given {
            _ if player == self.viewer => Commend::Own,
            Some(given) if given == player => Commend::Given,
            Some(_) => Commend::Used,
            None => Commend::Open,
        }
    }
}

fn cell(text: impl Into<String>, tone: Tone) -> Cell {
    Cell { text: text.into(), tone, ..Cell::default() }
}

fn text(text: impl Into<String>, tone: Tone) -> Section {
    Section::Text(cell(text, tone))
}

fn portraits(report: &Report) -> impl Iterator<Item = Section> + '_ {
    report.sides().into_iter().map(move |side| Section::Portraits {
        side,
        title: team_name(side),
        heroes: report
            .members(side)
            .map(|l| Portrait { player: l.entry.player, side, name: l.entry.name.clone(), received: l.commended, commend: report.commend_of(l.entry.player) })
            .collect(),
    })
}

fn team_totals(report: &Report) -> impl Iterator<Item = Section> + '_ {
    report.sides().into_iter().map(move |side| {
        let sum = |of: fn(&Entry) -> i64| report.members(side).map(|l| of(&l.entry)).sum::<i64>();
        let line = format!(
            "{}: {} kills / {} deaths / {} assists, {} Gold, {} XP",
            team_name(side),
            sum(|e| e.kills),
            sum(|e| e.deaths),
            sum(|e| e.assists),
            sum(|e| e.gold),
            sum(|e| e.experience)
        );
        text(line, Tone::Team(side))
    })
}

fn items_text(e: &Entry) -> String {
    if e.item_names.is_empty() {
        return NO_ITEMS.to_owned();
    }
    e.item_names.join(", ")
}

fn style_cell(e: &Entry, key: &str, tone: Tone) -> Cell {
    match e.style.iter().find(|s| s.0 == key) {
        Some(&(_, percent)) => Cell { percent: Some(percent.min(PERCENT_MAX)), ..cell(format!("{percent}%"), tone) },
        None => cell(NOT_TRACKED, Tone::Muted),
    }
}

fn comparison(report: &Report, choice: &Choice) -> Vec<Section> {
    let Some((a, b)) = report.pair(choice) else { return vec![text(NO_PICK, Tone::Muted)] };
    let (a, b) = (&a.entry, &b.entry);
    let (left, right) = (Tone::Team(a.team), Tone::Team(b.team));
    let rate = |n: i64| per_minute(n, report.seconds).to_string();
    let rows: [(&str, &dyn Fn(&Entry) -> String); 11] = [
        ("Level", &|e| e.level.to_string()),
        ("K / D / A", &|e| format!("{} / {} / {}", e.kills, e.deaths, e.assists)),
        ("Gold per minute", &|e| rate(e.gold)),
        ("XP per minute", &|e| rate(e.experience)),
        ("Gold", &|e| e.gold.to_string()),
        ("Experience", &|e| e.experience.to_string()),
        ("Last hits", &|e| e.last_hits.to_string()),
        ("Denies", &|e| e.denies.to_string()),
        ("Damage dealt", &|e| e.damage_dealt.to_string()),
        ("Healing", &|e| e.healing.to_string()),
        ("Items", &items_text),
    ];
    let grid = |cells: Vec<Cell>| Section::Grid { columns: 3, first: 1, cells };
    let compared = rows.iter().flat_map(|(name, of)| [cell(of(a), left), cell(*name, Tone::Muted), cell(of(b), right)]).collect();
    let styles = STYLES
        .iter()
        .flat_map(|&(key, name, formula)| [style_cell(a, key, left), Cell { tip: formula, ..cell(name, Tone::Accent) }, style_cell(b, key, right)])
        .collect();
    vec![
        grid(vec![cell(a.name.as_str(), left), cell("vs", Tone::Muted), cell(b.name.as_str(), right)]),
        grid(compared),
        text("Play style in this match", Tone::Accent),
        grid(styles),
    ]
}

fn overview(report: &Report, choice: &Choice) -> Vec<Section> {
    let mut out: Vec<Section> = portraits(report).collect();
    if choice.team {
        out.extend(team_totals(report));
        out.push(text(NO_PICK, Tone::Muted));
    } else {
        out.push(Section::TeamViewButton);
        out.extend(comparison(report, choice));
    }
    out
}

fn scoreboard(report: &Report) -> Vec<Section> {
    let mut out = Vec::new();
    for side in report.sides() {
        let mut cells: Vec<Cell> = WIN_COLUMNS.iter().map(|&title| cell(title, Tone::Muted)).collect();
        for Line { entry: e, .. } in report.members(side) {
            let tone = if e.player == report.viewer { Tone::Me } else { Tone::Plain };
            cells.push(cell(e.name.as_str(), tone));
            let values = [e.kills, e.deaths, e.assists, e.last_hits, e.denies, e.gold, e.experience, e.damage_dealt, e.damage_taken, e.healing, e.items, e.rating];
            cells.extend(values.iter().map(|n| cell(n.to_string(), tone)));
            cells.push(cell(e.grade, tone));
        }
        out.push(text(team_name(side), Tone::Team(side)));
        out.push(Section::Grid { columns: WIN_COLUMNS.len(), first: NAME_COLUMNS, cells });
    }
    out
}

fn graphs(report: &Report, choice: &Choice) -> Vec<Section> {
    let Some((a, b)) = report.pair(choice) else { return vec![text(NO_PICK, Tone::Muted)] };
    let mut out = vec![text(GRAPHS_NOTE, Tone::Muted)];
    for (at, title) in GRAPHS.into_iter().enumerate() {
        let (left, right) = (&a.graphs[at], &b.graphs[at]);
        if left.is_empty() && right.is_empty() {
            out.push(text(title, Tone::Accent));
            out.push(text(NO_SAMPLES, Tone::Muted));
            continue;
        }
        if at == BUFF_GRAPH && report.lines.iter().all(|line| line.graphs[at].iter().all(|&seconds| seconds == 0)) {
            continue;
        }
        let peak = left.iter().chain(right).copied().max().unwrap_or(0).max(0);
        let series = |line: &Line, values: &[i64]| (line.entry.name.clone(), line.entry.team, values.to_vec());
        out.push(Section::Graph { title, series: [series(a, left), series(b, right)], peak });
    }
    out
}

fn mvp(report: &Report) -> Vec<Section> {
    if report.lines.is_empty() {
        return vec![text(NOT_TRACKED, Tone::Muted)];
    }
    let podium = report.lines.iter().take(MVP_ROWS).enumerate();
    let mut out: Vec<Section> =
        podium.map(|(at, Line { entry: e, .. })| text(format!("{} {} ({})  rating {}, grade {}", at + 1, e.name, team_name(e.team), e.rating, e.grade), Tone::Team(e.team))).collect();
    out.push(text(MVP_FORMULA, Tone::Muted));
    out
}

pub fn match_length(report: &Report) -> String {
    format!("Match length {}", clock(report.seconds))
}

pub fn page(report: &Report, choice: &Choice) -> Vec<Section> {
    match choice.tab {
        Tab::Overview => overview(report, choice),
        Tab::Scoreboard => scoreboard(report),
        Tab::Graphs => graphs(report, choice),
        Tab::Mvp => mvp(report),
    }
}

fn plain(section: &Section, out: &mut Vec<String>) {
    match section {
        Section::Text(cell) => out.push(cell.text.clone()),
        Section::Portraits { title, heroes, .. } => {
            out.push(format!("{title}: {}", heroes.iter().map(|h| h.name.as_str()).collect::<Vec<_>>().join(", ")));
        }
        Section::Grid { columns, cells, .. } => {
            out.extend(cells.chunks((*columns).max(1)).map(|row| row.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join("  ")));
        }
        Section::Graph { title, series, .. } => {
            out.push((*title).to_owned());
            out.extend(series.iter().map(|(name, _, values)| format!("{name}: {}", numbers(values))));
        }
        Section::TeamViewButton => {}
    }
}

pub fn summary(report: &Report) -> Vec<String> {
    let mut out = vec![format!("{} wins", team_name(report.winner)), match_length(report)];
    let choice = Choice::default();
    let sections = team_totals(report).chain(scoreboard(report)).chain(mvp(report)).chain(comparison(report, &choice));
    for section in sections {
        plain(&section, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(player: u8, team: i64, kills: i64) -> Entry {
        Entry { player, team, name: format!("H{player}"), kills, last_hits: 10 * i64::from(player), gold: 600, level: 7, ..Entry::default() }
    }

    fn report() -> Report {
        let mut ranked = match_stats::evaluate(vec![entry(0, 0, 4), entry(1, 0, 1), entry(5, 1, 2)], 125);
        match_stats::play_style(&mut ranked, 125);
        ranked[0].item_names = vec!["boots".to_owned(), "tango".to_owned()];
        let mut stats = match_stats::State::default();
        stats.ranked = Some(ranked);
        stats.seconds = Some(125);
        let commend = View { given: Some(5), received: BTreeMap::from([(5, 1)]) };
        Report::collect(&stats, 1, 0, &commend)
    }

    fn texts(sections: &[Section]) -> Vec<String> {
        let mut out = Vec::new();
        for section in sections {
            plain(section, &mut out);
        }
        out
    }

    #[test]
    fn a_report_survives_the_event_channel() {
        let mut sent = report();
        sent.lines[0].graphs[0] = vec![100, 250];
        let panel = Panel::decode(&sent.encode().encode()).expect("a panel");
        assert_eq!(Report::decode(&panel), Some(sent));
    }

    #[test]
    fn the_viewer_is_compared_first_and_a_picked_hero_replaces_them() {
        let report = report();
        let mut choice = Choice::default();
        let named = |choice: &Choice| report.pair(choice).map(|(a, b)| (a.entry.player, b.entry.player));
        assert_eq!(named(&choice), Some((1, 5)));
        choice.team = true;
        choice.pick_hero(0, 0);
        assert_eq!(named(&choice), Some((0, 5)));
        assert!(!choice.team);
        choice.pick_hero(1, 9);
        assert_eq!(named(&choice), None);
        assert_eq!(texts(&comparison(&report, &choice)), [NO_PICK]);
    }

    #[test]
    fn the_team_view_sums_each_side() {
        let choice = Choice { team: true, ..Choice::default() };
        let shown = texts(&page(&report(), &choice));
        assert!(shown.contains(&"The Sentinel: 5 kills / 0 deaths / 0 assists, 1200 Gold, 0 XP".to_owned()), "{shown:?}");
        assert!(shown.contains(&"The Scourge: 2 kills / 0 deaths / 0 assists, 600 Gold, 0 XP".to_owned()));
    }

    #[test]
    fn the_scoreboard_lists_each_side_under_its_name_with_every_counter_of_its_heroes() {
        let choice = Choice { tab: Tab::Scoreboard, ..Choice::default() };
        let shown = texts(&page(&report(), &choice));
        let heads: Vec<usize> = ["The Sentinel", "The Scourge"].iter().map(|side| shown.iter().position(|line| line == side).expect("the side is named")).collect();
        let row = |name: &str| shown.iter().position(|line| line.starts_with(name)).expect("the hero is listed");
        assert!(heads[0] < row("H0") && row("H0") < heads[1] && row("H1") < heads[1] && heads[1] < row("H5"), "{shown:?}");
        let sections = page(&report(), &choice);
        let grids: Vec<&Vec<Cell>> = sections.iter().filter_map(|section| if let Section::Grid { cells, .. } = section { Some(cells) } else { None }).collect();
        assert_eq!(grids.iter().map(|cells| cells.len()).collect::<Vec<_>>(), [WIN_COLUMNS.len() * 3, WIN_COLUMNS.len() * 2]);
        let podium = texts(&page(&report(), &Choice { tab: Tab::Mvp, ..Choice::default() }));
        assert!(podium[0].starts_with("1 H5 (The Scourge)") && podium[1].starts_with("2 H0 (The Sentinel)"), "{podium:?}");
    }

    #[test]
    fn the_comparison_shows_nothing_that_was_never_measured() {
        let mut report = report();
        report.lines.iter_mut().for_each(|line| line.entry.style = STYLES.iter().map(|style| (style.0, 50)).collect());
        let shown = texts(&page(&report, &Choice::default()));
        assert!(shown.iter().any(|line| line.contains("Farming")), "{shown:?}");
        assert!(shown.iter().all(|line| !line.contains(NOT_TRACKED)), "{shown:?}");
    }

    #[test]
    fn a_player_commends_once_and_never_themselves() {
        let mut report = report();
        assert_eq!([1, 5, 0].map(|p| report.commend_of(p)), [Commend::Own, Commend::Given, Commend::Used]);
        report.given = None;
        assert_eq!(report.commend_of(0), Commend::Open);
    }

    #[test]
    fn graphs_without_a_full_minute_say_so() {
        let choice = Choice { tab: Tab::Graphs, ..Choice::default() };
        let shown = texts(&page(&report(), &choice));
        assert_eq!(shown.iter().filter(|line| *line == NO_SAMPLES).count(), GRAPHS.len());
        assert_eq!(match_length(&report()), "Match length 2:05");
    }

    #[test]
    fn a_match_in_which_no_hero_had_a_buff_draws_no_buff_graph() {
        let choice = Choice { tab: Tab::Graphs, ..Choice::default() };
        let mut report = report();
        for line in &mut report.lines {
            line.graphs = [0; GRAPHS.len()].map(|_| vec![0, 0]);
        }
        let titles = |report: &Report| {
            let titled = |section: &Section| if let Section::Graph { title, .. } = section { Some(*title) } else { None };
            page(report, &choice).iter().filter_map(titled).collect::<Vec<_>>()
        };
        assert_eq!(titles(&report), [GRAPHS[0], GRAPHS[2], GRAPHS[3]]);
        report.lines[0].graphs[BUFF_GRAPH][1] = 7;
        assert_eq!(titles(&report), GRAPHS);
    }
}
