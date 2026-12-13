use chrono::{Datelike, NaiveDate, Utc};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DateSide {
    From,
    To,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DatePickerView {
    pub year: i32,
    pub month: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateRange {
    pub first: NaiveDate,
    pub last: NaiveDate,
}

const MIN_YEAR: i32 = 1;
const MAX_YEAR: i32 = 9999;

fn min_date() -> NaiveDate {
    NaiveDate::from_ymd_opt(MIN_YEAR, 1, 1).expect("year 1 is a valid date")
}

fn max_date() -> NaiveDate {
    NaiveDate::from_ymd_opt(MAX_YEAR, 12, 31).expect("year 9999 is a valid date")
}

impl Default for DateRange {
    fn default() -> Self {
        Self::unbounded()
    }
}

impl DateRange {
    pub fn unbounded() -> Self {
        Self {
            first: min_date(),
            last: max_date(),
        }
    }

    pub fn contains(self, date: NaiveDate) -> bool {
        (self.first..=self.last).contains(&date)
    }
}

impl DatePickerView {
    fn from_date(date: NaiveDate) -> Self {
        Self {
            year: date.year(),
            month: date.month(),
        }
    }

    pub fn new(date: Option<NaiveDate>, range: DateRange) -> Self {
        let date = date.unwrap_or_else(|| Utc::now().date_naive());
        Self::from_date(date.clamp(range.first, range.last))
    }

    pub fn shifted(self, delta: i32, range: DateRange) -> Self {
        let month = i32::try_from(self.month).unwrap_or(1);
        let total = self.year * 12 + month - 1 + delta;
        let year = total.div_euclid(12).clamp(MIN_YEAR, MAX_YEAR);
        let shifted = Self {
            year,
            month: u32::try_from(total.rem_euclid(12)).unwrap_or(0) + 1,
        };
        shifted.clamp(Self::from_date(range.first), Self::from_date(range.last))
    }

    pub fn first_day(self) -> NaiveDate {
        NaiveDate::from_ymd_opt(self.year, self.month, 1).unwrap_or_else(|| Utc::now().date_naive())
    }

    pub fn days_in_month(self) -> u32 {
        days_in_month(self.year, self.month)
    }
}

#[derive(Debug, Clone)]
pub struct CustomDateRange {
    pub from_text: String,
    pub to_text: String,
    pub from: NaiveDate,
    pub to: NaiveDate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatePickerOpen {
    pub side: DateSide,
    pub view: DatePickerView,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DateInputAction {
    Edited(String),
    Submitted,
    TogglePicker,
    ShiftMonth(i32),
    Picked(NaiveDate),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Year,
    Month,
    Day,
}

impl Field {
    fn width(self) -> usize {
        match self {
            Self::Year => 4,
            Self::Month | Self::Day => 2,
        }
    }

    fn chrono(self) -> &'static str {
        match self {
            Self::Year => "%Y",
            Self::Month => "%m",
            Self::Day => "%d",
        }
    }
}

/// The date layout declared by the locale. The pattern uses the tokens
/// `YYYY`, `MM` and `DD` in any order, separated by the same single character;
/// it drives the calendar's output, parsing, and correction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatePattern {
    order: [Field; 3],
    separator: &'static str,
}

impl DatePattern {
    pub fn new(format: &'static str) -> Self {
        Self::from_pattern(format).unwrap_or_else(|| {
            Self::from_pattern("YYYY-MM-DD").expect("the ISO date pattern is valid")
        })
    }

    fn from_pattern(source: &'static str) -> Option<Self> {
        let separator_at = source.find(|c: char| !c.is_ascii_alphanumeric())?;
        let separator_len = source[separator_at..].chars().next()?.len_utf8();
        let separator = &source[separator_at..separator_at + separator_len];
        let field_for = |part: &str| match part {
            "YYYY" => Some(Field::Year),
            "MM" => Some(Field::Month),
            "DD" => Some(Field::Day),
            _ => None,
        };
        let mut parts = source.split(separator);
        let (Some(first), Some(second), Some(third), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return None;
        };
        Some(Self {
            order: [field_for(first)?, field_for(second)?, field_for(third)?],
            separator,
        })
    }

    fn chrono_format(self) -> String {
        let mut format = String::new();
        for (index, field) in self.order.iter().enumerate() {
            if index > 0 {
                format.push_str(self.separator);
            }
            format.push_str(field.chrono());
        }
        format
    }

    pub fn format(self, date: NaiveDate) -> String {
        date.format(&self.chrono_format()).to_string()
    }

    pub fn parse(self, value: &str) -> Option<NaiveDate> {
        NaiveDate::parse_from_str(value.trim(), &self.chrono_format()).ok()
    }

    pub fn secs(date: NaiveDate) -> u64 {
        date.and_hms_opt(0, 0, 0)
            .expect("midnight is a valid time")
            .and_utc()
            .timestamp() as u64
    }

    #[cfg(test)]
    pub fn to_secs(self, value: &str) -> Option<u64> {
        self.parse(value).map(Self::secs)
    }

    /// Fold whatever the user typed into the locale's layout: keep the digits,
    /// respect group boundaries so editing one field doesn't shift the others,
    /// insert separators and clamp complete fields to a real calendar date.
    pub fn correct(self, raw: &str) -> String {
        let mut groups: Vec<String> = Vec::new();
        let mut current = String::new();
        let mut digits = 0;
        for character in raw.chars() {
            if !character.is_ascii_digit() {
                if !current.is_empty() {
                    groups.push(std::mem::take(&mut current));
                }
                continue;
            }
            if digits == 8 {
                break;
            }
            current.push(character);
            digits += 1;
        }
        if !current.is_empty() {
            groups.push(current);
        }

        let mut parts: [Option<String>; 3] = [None, None, None];
        let mut group_index = 0;
        let mut carry = String::new();
        for (position, field) in self.order.into_iter().enumerate() {
            let mut part = std::mem::take(&mut carry);
            if let Some(group) = groups.get(group_index) {
                part.push_str(group);
                group_index += 1;
            }
            if part.len() > field.width() {
                carry = part.split_off(field.width());
            }
            if part.len() < field.width() {
                if carry.is_empty() && group_index == groups.len() {
                    parts[position] = Some(part);
                    break;
                }
                part = format!("{:0>width$}", part, width = field.width());
            }
            parts[position] = Some(part);
        }

        let complete = |field: Field| -> Option<u32> {
            let position = self
                .order
                .iter()
                .position(|candidate| *candidate == field)?;
            parts[position]
                .as_deref()
                .filter(|value| value.len() == field.width())
                .and_then(|value| value.parse().ok())
        };
        let year = complete(Field::Year).map(|value| value.clamp(1, MAX_YEAR as u32));
        let month = complete(Field::Month).map(|value| value.clamp(1, 12));
        let day = complete(Field::Day).map(|value| {
            let reference = year
                .and_then(|value| i32::try_from(value).ok())
                .unwrap_or_else(|| Utc::now().year());
            value.clamp(1, days_in_month(reference, month.unwrap_or(1)))
        });

        let rendered: [Option<String>; 3] = std::array::from_fn(|position| {
            let field = self.order[position];
            let clamped = match field {
                Field::Year => year,
                Field::Month => month,
                Field::Day => day,
            };

            complete(field).and(clamped).map_or_else(
                || parts[position].clone(),
                |value| Some(format!("{:0>width$}", value, width = field.width())),
            )
        });

        let mut result = String::new();
        for (position, part) in rendered.iter().enumerate() {
            if position > 0 && rendered[..position].iter().any(Option::is_some) {
                result.push_str(self.separator);
            }
            if let Some(part) = part {
                result.push_str(part);
            }
        }
        result
    }
}

pub(crate) fn days_in_month(year: i32, month: u32) -> u32 {
    let first = NaiveDate::from_ymd_opt(year, month, 1);
    let next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    };
    first
        .zip(next)
        .and_then(|(first, next)| u32::try_from((next - first).num_days()).ok())
        .unwrap_or(31)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pattern(format: &'static str) -> DatePattern {
        DatePattern::from_pattern(format).unwrap()
    }

    #[test]
    fn corrects_separators_and_impossible_days() {
        let iso = pattern("YYYY-MM-DD");
        assert_eq!(iso.correct("2024-2-31"), "2024-02-29");
        assert_eq!(iso.correct("2024-02-3"), "2024-02-3");
        assert_eq!(iso.correct("2024-13-01"), "2024-12-01");
        assert_eq!(iso.correct("20240101"), "2024-01-01");
        assert_eq!(iso.correct("2024-1-01"), "2024-01-01");
        assert_eq!(iso.correct("2024/01/01"), "2024-01-01");
    }

    #[test]
    fn uses_the_locales_order_and_separator() {
        let german = pattern("DD.MM.YYYY");
        assert_eq!(german.correct("3.2.2024"), "03.02.2024");
        assert_eq!(
            german.parse("29.02.2024"),
            NaiveDate::from_ymd_opt(2024, 2, 29)
        );
        assert_eq!(
            german.format(NaiveDate::from_ymd_opt(2024, 3, 2).unwrap()),
            "02.03.2024"
        );
        let expected = NaiveDate::from_ymd_opt(2024, 3, 2)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp() as u64;
        assert_eq!(german.to_secs("02.03.2024"), Some(expected));
    }

    #[test]
    fn rejects_patterns_without_all_three_fields() {
        assert!(DatePattern::from_pattern("YYYY-MM").is_none());
    }

    #[test]
    fn shifting_months_crosses_year_boundaries() {
        let unbounded = DateRange::default();
        let view = DatePickerView::new(NaiveDate::from_ymd_opt(2024, 1, 15), unbounded);
        assert_eq!(
            view.shifted(-1, unbounded),
            DatePickerView {
                year: 2023,
                month: 12
            }
        );
        assert_eq!(
            view.shifted(12, unbounded),
            DatePickerView {
                year: 2025,
                month: 1
            }
        );
    }

    #[test]
    fn the_picker_stays_inside_the_available_range() {
        let range = DateRange {
            first: NaiveDate::from_ymd_opt(2024, 3, 5).unwrap(),
            last: NaiveDate::from_ymd_opt(2024, 8, 20).unwrap(),
        };
        let view = DatePickerView::new(NaiveDate::from_ymd_opt(2023, 12, 1), range);
        assert_eq!(
            view,
            DatePickerView {
                year: 2024,
                month: 3
            }
        );
        assert_eq!(view.shifted(-1, range), view);
        assert_eq!(
            view.shifted(6, range),
            DatePickerView {
                year: 2024,
                month: 8
            }
        );
        assert!(range.contains(NaiveDate::from_ymd_opt(2024, 3, 5).unwrap()));
        assert!(!range.contains(NaiveDate::from_ymd_opt(2024, 3, 4).unwrap()));
    }

    #[test]
    fn seconds_are_midnight_utc() {
        let pattern = pattern("YYYY-MM-DD");
        assert_eq!(
            pattern.to_secs("2026-12-09").unwrap() + 86_400,
            pattern.to_secs("2026-12-10").unwrap()
        );
        assert_eq!(pattern.to_secs("09/12/2026"), None);
    }
}
