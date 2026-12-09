use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Draft,
    Published,
    Unpublished,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Insufficient { need: u32, have: u32 },
    AlreadyOwned(String),
    Unknown(String),
    NoCover,
    AgeRatingMissing,
    BadTransition(Status),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Account {
    pub name: String,
    pub guest: bool,
    pub credits: u32,
    pub owns: BTreeSet<String>,
    pub friends: BTreeSet<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub price: u32,
    pub once: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Store {
    pub items: BTreeMap<String, Item>,
}

impl Store {
    pub fn buy(&self, acct: &mut Account, item: &str) -> Result<(), Error> {
        let Item { price, once } = self.items.get(item).copied().ok_or_else(|| Error::Unknown(item.to_owned()))?;
        if once && acct.owns.contains(item) {
            return Err(Error::AlreadyOwned(item.to_owned()));
        }
        if acct.credits < price {
            return Err(Error::Insufficient { need: price, have: acct.credits });
        }
        acct.credits -= price;
        acct.owns.insert(item.to_owned());
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    HigherIsBetter,
    LowerIsBetter,
}

#[derive(Clone, Debug)]
pub struct Board {
    pub direction: Direction,
    pub best: BTreeMap<String, i64>,
}

impl Board {
    pub fn new(direction: Direction) -> Board {
        Board { direction, best: BTreeMap::new() }
    }

    fn better(&self, score: i64, than: i64) -> bool {
        match self.direction {
            Direction::HigherIsBetter => score > than,
            Direction::LowerIsBetter => score < than,
        }
    }

    pub fn submit(&mut self, player: &str, score: i64) {
        let keep = match self.best.get(player).copied() {
            Some(old) => self.better(score, old),
            None => true,
        };
        if keep {
            self.best.insert(player.to_owned(), score);
        }
    }

    pub fn top(&self) -> Vec<(String, i64)> {
        let mut rows: Vec<(String, i64)> = self.best.iter().map(|(p, s)| (p.clone(), *s)).collect();
        rows.sort_by(|a, b| if self.direction == Direction::HigherIsBetter { b.1.cmp(&a.1) } else { a.1.cmp(&b.1) });
        rows
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    pub status: Status,
    pub cover: Option<String>,
    pub age_rating: Option<u8>,
    pub likes: BTreeSet<String>,
}

impl Listing {
    pub fn new() -> Listing {
        Listing { status: Status::Draft, cover: None, age_rating: None, likes: BTreeSet::new() }
    }

    pub fn publish(&mut self) -> Result<(), Error> {
        if self.status == Status::Published {
            return Err(Error::BadTransition(Status::Published));
        }
        if self.cover.is_none() {
            return Err(Error::NoCover);
        }
        if self.age_rating.is_none() {
            return Err(Error::AgeRatingMissing);
        }
        self.status = Status::Published;
        Ok(())
    }

    pub fn unpublish(&mut self) -> Result<(), Error> {
        if self.status != Status::Published {
            return Err(Error::BadTransition(self.status));
        }
        self.status = Status::Unpublished;
        Ok(())
    }

    pub fn like(&mut self, who: &str) -> bool {
        self.likes.insert(who.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        let mut s = Store::default();
        s.items.insert("hat".to_owned(), Item { price: 30, once: true });
        s.items.insert("potion".to_owned(), Item { price: 5, once: false });
        s
    }

    #[test]
    fn a_buy_takes_credits_and_shows_in_owns() {
        let mut ana = Account { name: "ana".to_owned(), credits: 40, ..Account::default() };
        store().buy(&mut ana, "hat").expect("buys");
        assert_eq!(ana.credits, 10);
        assert!(ana.owns.contains("hat"));
    }

    #[test]
    fn a_once_item_cannot_be_bought_twice_and_a_poor_buyer_is_refused() {
        let s = store();
        let mut ana = Account { credits: 100, ..Account::default() };
        s.buy(&mut ana, "hat").unwrap();
        assert_eq!(s.buy(&mut ana, "hat"), Err(Error::AlreadyOwned("hat".to_owned())));
        let mut ben = Account { credits: 1, ..Account::default() };
        assert_eq!(s.buy(&mut ben, "potion"), Err(Error::Insufficient { need: 5, have: 1 }));
        assert_eq!(s.buy(&mut ben, "crown"), Err(Error::Unknown("crown".to_owned())));
    }

    #[test]
    fn a_score_lands_on_the_board_once_per_player_in_its_direction() {
        let mut best = Board::new(Direction::HigherIsBetter);
        best.submit("ana", 40);
        best.submit("ana", 25);
        best.submit("ben", 60);
        assert_eq!(best.top(), vec![("ben".to_owned(), 60), ("ana".to_owned(), 40)]);
        let mut race = Board::new(Direction::LowerIsBetter);
        race.submit("ana", 40);
        race.submit("ana", 25);
        race.submit("ben", 30);
        assert_eq!(race.top(), vec![("ana".to_owned(), 25), ("ben".to_owned(), 30)]);
    }

    #[test]
    fn publish_needs_a_cover_and_an_age_rating_and_changes_status() {
        let mut l = Listing::new();
        assert_eq!(l.publish(), Err(Error::NoCover));
        l.cover = Some("cover.png".to_owned());
        assert_eq!(l.publish(), Err(Error::AgeRatingMissing));
        l.age_rating = Some(12);
        l.publish().unwrap();
        assert_eq!(l.status, Status::Published);
        assert_eq!(l.publish(), Err(Error::BadTransition(Status::Published)));
        l.unpublish().unwrap();
        assert_eq!(l.status, Status::Unpublished);
        assert!(l.like("ana") && !l.like("ana"));
    }
}
