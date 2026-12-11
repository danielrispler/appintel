//! The provider catalogue (`gdpr-pack.md` section 4.1): the package list the
//! TypeScript extractor recognises SDK clients by, and per provider an entry
//! of vendor claims with provenance. The embedded catalogue holds the
//! development set's providers only; trusted configuration can name another
//! file in the same format, which then replaces it.

use appintel_model::{
    CatalogueLocator, DropReason, GapReason, ProviderPackages, ReqResult, Value, content_sha256,
};
use serde::{Deserialize, Deserializer, de::Error as _};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    io::{self, Read},
    path::Path,
    str::FromStr,
    sync::LazyLock,
    time::{SystemTime, UNIX_EPOCH},
};

/// Days after retrieval when an entry goes stale, unless trusted
/// configuration sets `catalogue_freshness_days`.
pub const DEFAULT_FRESHNESS_DAYS: u32 = 365;

/// A catalogue file larger than this is refused.
const MAX_BYTES: u64 = 16 * 1024 * 1024;

/// A loaded provider catalogue.
#[derive(Clone, Debug)]
pub struct Catalogue {
    /// Lowercase SHA-256 of the file's bytes. It enters the basis.
    pub sha256: String,
    pub packages: ProviderPackages,
    /// Provider id to its entry.
    pub entries: BTreeMap<String, Entry>,
}

/// What a provider says about itself, with where it said it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// The provider's legal name.
    pub organisation: String,
    /// Other names a declaration may use for the provider, such as its
    /// brand; each merges with this entry's recipient.
    #[serde(default)]
    pub aliases: Vec<String>,
    /// Country of the legal seat.
    pub legal_seat: String,
    /// Regions a customer can choose.
    pub offered_regions: Vec<String>,
    /// Where the provider advertises that it processes data.
    pub processing_locations: Vec<String>,
    /// Recipient categories, matched against a notice's categories.
    pub recipient_categories: Vec<String>,
    /// Whether choosing a region fixes where data is processed.
    pub region_fixes_processing: bool,
    /// Static hosts that belong to the provider.
    #[serde(default)]
    pub hosts: Vec<String>,
    pub provenance: Provenance,
    /// Stale from this date even inside the freshness period.
    #[serde(default)]
    pub review_by: Option<Date>,
    pub status: Status,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    pub source_url: String,
    pub retrieved: Date,
    /// What the source does not say.
    pub limitations: String,
}

/// An entry's epistemic status: always a vendor claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    VendorClaim,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::VendorClaim => "vendor claim",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    packages: BTreeMap<String, String>,
    prefixes: BTreeMap<String, String>,
    entries: BTreeMap<String, Entry>,
}

static EMBEDDED: LazyLock<Catalogue> = LazyLock::new(|| {
    Catalogue::parse(include_bytes!("../catalogue.json")).expect("the embedded catalogue is valid")
});

impl Catalogue {
    /// The development catalogue compiled into AppIntel.
    pub fn embedded() -> &'static Catalogue {
        &EMBEDDED
    }

    pub fn parse(bytes: &[u8]) -> Result<Catalogue, serde_json::Error> {
        let file: File = serde_json::from_slice(bytes)?;
        Ok(Catalogue {
            sha256: content_sha256(bytes),
            packages: ProviderPackages {
                packages: file.packages,
                prefixes: file.prefixes,
            },
            entries: file.entries,
        })
    }

    /// The catalogue at `trusted`, the path trusted configuration names, or
    /// the embedded one when it names none.
    pub fn load(trusted: Option<&Path>) -> io::Result<Catalogue> {
        let Some(path) = trusted else {
            return Ok(Catalogue::embedded().clone());
        };
        read(path)
            .map_err(|error| io::Error::new(error.kind(), format!("provider catalogue: {error}")))
    }

    /// The entries stale on `on`: `freshness_days` or more after retrieval,
    /// or on or after their review date.
    pub fn stale_entries(&self, on: Date, freshness_days: u32) -> BTreeSet<String> {
        self.entries
            .iter()
            .filter(|(_, entry)| {
                on.0 >= entry.provenance.retrieved.0 + i64::from(freshness_days)
                    || entry.review_by.is_some_and(|review| on >= review)
            })
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// The locator of an entry in this catalogue.
    pub fn locator(&self, entry_id: &str) -> Option<CatalogueLocator> {
        self.entries
            .contains_key(entry_id)
            .then(|| CatalogueLocator {
                catalogue_sha256: self.sha256.clone(),
                entry_id: entry_id.to_owned(),
            })
    }

    /// Reads a locator back from this catalogue.
    pub fn read_back(&self, locator: &CatalogueLocator) -> Result<&Entry, DropReason> {
        locator.read_back(&self.sha256, self.entries.get(&locator.entry_id))
    }
}

/// A check's result that rests on the catalogue entries `entries`: needs
/// review while any of them is stale on the evaluation date, unless it is
/// already unknown. Coverage names the stale entries.
pub fn needs_review_when_stale(
    mut result: ReqResult,
    entries: &[&str],
    stale: &BTreeSet<String>,
) -> ReqResult {
    let named: Vec<&str> = entries
        .iter()
        .copied()
        .filter(|entry| stale.contains(*entry))
        .collect();
    if named.is_empty() {
        return result;
    }
    if result.value != Value::Unknown {
        result.value = Value::NeedsReview;
    }
    result.coverage.complete = false;
    (result.coverage.statement).push_str(&format!("; stale catalogue entry: {}", named.join(", ")));
    result.coverage = result.coverage.with_gap(GapReason::StaleCatalogueEntry, []);
    result
}

fn read(path: &Path) -> io::Result<Catalogue> {
    let file = std::fs::File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a regular file",
        ));
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "larger than 16 MiB",
        ));
    }
    Catalogue::parse(&bytes).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// A calendar date (UTC), as days since 1970-01-01.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date(i64);

impl Date {
    /// The UTC date of `time`.
    pub fn of(time: SystemTime) -> Date {
        let seconds = match time.duration_since(UNIX_EPOCH) {
            Ok(after) => after.as_secs() as i64,
            Err(before) => -(before.duration().as_secs() as i64),
        };
        Date(seconds.div_euclid(86_400))
    }
}

#[derive(Debug)]
pub struct InvalidDate;

impl fmt::Display for InvalidDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a valid YYYY-MM-DD date")
    }
}

impl std::error::Error for InvalidDate {}

impl FromStr for Date {
    type Err = InvalidDate;

    /// A `YYYY-MM-DD` date that exists in the Gregorian calendar.
    fn from_str(text: &str) -> Result<Date, InvalidDate> {
        let bytes = text.as_bytes();
        let digits = |range: std::ops::Range<usize>| -> Result<i64, InvalidDate> {
            let part = &bytes[range];
            if !part.iter().all(u8::is_ascii_digit) {
                return Err(InvalidDate);
            }
            Ok(part.iter().fold(0, |n, b| n * 10 + i64::from(b - b'0')))
        };
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return Err(InvalidDate);
        }
        let (year, month, day) = (digits(0..4)?, digits(5..7)?, digits(8..10)?);
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let length = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => return Err(InvalidDate),
        };
        if !(1..=length).contains(&day) {
            return Err(InvalidDate);
        }
        // Days from civil (Howard Hinnant's algorithm), with March as the
        // first month so the leap day ends the year.
        let y = if month <= 2 { year - 1 } else { year };
        let era = y.div_euclid(400);
        let year_of_era = y - era * 400;
        let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        Ok(Date(era * 146_097 + day_of_era - 719_468))
    }
}

impl<'de> Deserialize<'de> for Date {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Date, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(D::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_count_days_from_the_unix_epoch() {
        // Known values: the epoch, a leap day, and the day after it.
        assert_eq!("1970-01-01".parse::<Date>().unwrap(), Date(0));
        assert_eq!("2000-02-29".parse::<Date>().unwrap(), Date(11_016));
        assert_eq!("2000-03-01".parse::<Date>().unwrap(), Date(11_017));
        assert_eq!("2026-12-11".parse::<Date>().unwrap(), Date(20_798));
        assert!("1900-02-29".parse::<Date>().is_err());
        assert!("2026-13-01".parse::<Date>().is_err());
        assert!("2026-1-01".parse::<Date>().is_err());
        assert_eq!(
            Date::of(UNIX_EPOCH + std::time::Duration::from_secs(20_798 * 86_400 + 3_600)),
            Date(20_798)
        );
    }
}
