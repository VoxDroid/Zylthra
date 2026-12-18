use rand::RngExt;
use rand_chacha::ChaCha8Rng;

use crate::schema::{CellValue, SemanticField};

const FIRST_NAMES: &[&str] = &[
    "Nora", "Marcus", "Sora", "Priya", "Lukas", "Amara", "Kenji", "Nadia", "Mateo", "Hannah",
    "Devon", "Mei", "Tariq", "Clara", "Ronan", "Yuki", "Sofia", "Julian", "Aisha", "Owen", "Freya",
    "Caleb", "Linnea", "Arjun", "Camille", "Hector", "Zara", "Nolan", "Tessa", "Kieran", "Mina",
    "Rafael",
];

const LAST_NAMES: &[&str] = &[
    "Halvorsen",
    "Okafor",
    "Takahashi",
    "Lindqvist",
    "Patel",
    "Moreau",
    "Castillo",
    "Kowalski",
    "Alvarez",
    "Haddad",
    "Chen",
    "Sorensen",
    "Bennett",
    "Nakamura",
    "Reyes",
    "Bauer",
    "Mensah",
    "Petrova",
    "Rossi",
    "Gallagher",
    "Kim",
    "Delgado",
    "Fischer",
    "Ibrahim",
    "Santos",
    "Novak",
    "Keller",
    "Silva",
    "Cho",
    "Mercer",
    "Walsh",
    "Bianchi",
];

const COMPANIES: &[&str] = &[
    "Northstar Logistics",
    "Helios Grid Systems",
    "Verve Analytics",
    "Kestrel Cloud",
    "Meridian Robotics",
    "Boreal Health",
    "Alder Financial",
    "Strata Telemetry",
    "Cobalt Instruments",
    "Solstice Bio",
    "Cinder Freight",
    "Aegis Payments",
    "Quarry Dataworks",
    "Lumen Photonics",
    "Trellis Supply",
    "Harbor Freight Tech",
    "Keystone Energy",
    "Orchard Retail",
    "Pinnacle Freight",
    "Veridian Labs",
];

const JOB_TITLES: &[&str] = &[
    "Staff Data Engineer",
    "Site Reliability Engineer",
    "Product Operations Lead",
    "Principal Security Analyst",
    "QA Automation Architect",
    "Machine Learning Engineer",
    "Solutions Architect",
    "Analytics Manager",
    "Backend Systems Engineer",
    "Customer Success Director",
    "Platform Engineer",
    "Compliance Specialist",
    "Database Administrator",
    "Technical Program Manager",
    "Revenue Operations Analyst",
];

const COUNTRIES: &[&str] = &[
    "United States",
    "Germany",
    "Japan",
    "United Kingdom",
    "Canada",
    "Netherlands",
    "Singapore",
    "Australia",
    "France",
    "Sweden",
    "South Korea",
    "Brazil",
    "Spain",
    "Philippines",
];

const CITIES: &[&str] = &[
    "Seattle",
    "Munich",
    "Osaka",
    "Bristol",
    "Toronto",
    "Utrecht",
    "Singapore",
    "Melbourne",
    "Lyon",
    "Gothenburg",
    "Busan",
    "Curitiba",
    "Valencia",
    "Manila",
    "Austin",
    "Zurich",
];

const STREETS: &[&str] = &[
    "Cedar Ave",
    "Harbor Blvd",
    "Maple St",
    "Linden Way",
    "Parkside Dr",
    "Mercer Ln",
    "Alder Rd",
    "Summit Pkwy",
    "Riverview Ter",
    "Oakridge Ct",
    "Station Pl",
    "Market St",
];

const EMAIL_DOMAINS: &[&str] = &[
    "example.com",
    "northstar.example",
    "helios.example",
    "kestrel.example",
    "meridian.example",
    "alder.example",
    "strata.example",
    "cobalt.example",
];

const CURRENCIES: &[&str] = &[
    "USD", "EUR", "GBP", "JPY", "CAD", "AUD", "SGD", "CHF", "PHP",
];

const IBAN_COUNTRIES: &[&str] = &["DE", "NL", "GB", "FR", "ES", "SE"];

pub const MAX_PAD_WIDTH: usize = 64;

fn format_padded(val: i64, pad_width: usize) -> String {
    let w = pad_width.min(MAX_PAD_WIDTH);
    if val < 0 {
        let abs = val.unsigned_abs();
        let inner = w.saturating_sub(1);
        format!("-{abs:0>inner$}")
    } else {
        format!("{val:0>w$}")
    }
}

pub fn generate_sequence(
    row_index: usize,
    start: i64,
    step: i64,
    prefix: Option<&str>,
    pad_width: usize,
) -> CellValue {
    let val = start.saturating_add((row_index as i64).saturating_mul(step));
    if let Some(pref) = prefix {
        if pad_width > 0 {
            CellValue::String(format!("{pref}{}", format_padded(val, pad_width)))
        } else {
            CellValue::String(format!("{pref}{val}"))
        }
    } else if pad_width > 0 {
        CellValue::String(format_padded(val, pad_width))
    } else {
        CellValue::Int(val)
    }
}

pub fn generate_uuid(rng: &mut ChaCha8Rng) -> CellValue {
    let mut bytes = [0u8; 16];
    rng.fill(&mut bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let id = uuid::Uuid::from_bytes(bytes);
    CellValue::String(id.to_string())
}

pub fn generate_semantic(field: SemanticField, rng: &mut ChaCha8Rng) -> CellValue {
    let pick = |slice: &'static [&'static str], r: &mut ChaCha8Rng| -> &'static str {
        slice[r.random_range(0..slice.len())]
    };

    let s = match field {
        SemanticField::FirstName => pick(FIRST_NAMES, rng).to_string(),
        SemanticField::LastName => pick(LAST_NAMES, rng).to_string(),
        SemanticField::FullName => format!("{} {}", pick(FIRST_NAMES, rng), pick(LAST_NAMES, rng)),
        SemanticField::Email => {
            let first = pick(FIRST_NAMES, rng).to_ascii_lowercase();
            let last = pick(LAST_NAMES, rng).to_ascii_lowercase();
            let num: u16 = rng.random_range(10..999);
            let dom = pick(EMAIL_DOMAINS, rng);
            format!("{first}.{last}{num}@{dom}")
        }
        SemanticField::Phone => format!(
            "+1-{:03}-555-{:04}",
            rng.random_range(201..989),
            rng.random_range(1000..9999)
        ),
        SemanticField::Company => pick(COMPANIES, rng).to_string(),
        SemanticField::JobTitle => pick(JOB_TITLES, rng).to_string(),
        SemanticField::Country => pick(COUNTRIES, rng).to_string(),
        SemanticField::City => pick(CITIES, rng).to_string(),
        SemanticField::StreetAddress => {
            format!("{} {}", rng.random_range(100..9899), pick(STREETS, rng))
        }
        SemanticField::Ipv4 => {
            // RFC 5737 TEST-NET ranges (192.0.2.x, 198.51.100.x, 203.0.113.x) for privacy-safe fixtures
            match rng.random_range(0..3) {
                0 => format!("192.0.2.{}", rng.random_range(1..=254)),
                1 => format!("198.51.100.{}", rng.random_range(1..=254)),
                _ => format!("203.0.113.{}", rng.random_range(1..=254)),
            }
        }
        SemanticField::Url => {
            let dom = pick(EMAIL_DOMAINS, rng);
            let slug = pick(LAST_NAMES, rng).to_ascii_lowercase();
            format!("https://{dom}/v1/{slug}")
        }
        SemanticField::CurrencyCode => pick(CURRENCIES, rng).to_string(),
        SemanticField::Iban => {
            let cc = pick(IBAN_COUNTRIES, rng);
            let bban = format!(
                "{:04}{:04}{:04}{:04}",
                rng.random_range(1000..=9999),
                rng.random_range(1000..=9999),
                rng.random_range(1000..=9999),
                rng.random_range(1000..=9999)
            );
            // ISO 13616 Mod-97 check digits
            let mut rem: u32 = 0;
            for ch in format!("{bban}{cc}00").bytes() {
                if ch.is_ascii_digit() {
                    rem = (rem * 10 + (ch - b'0') as u32) % 97;
                } else {
                    let v = (ch - b'A' + 10) as u32;
                    rem = (rem * 10 + v / 10) % 97;
                    rem = (rem * 10 + v % 10) % 97;
                }
            }
            let check = 98 - rem;
            format!("{cc}{check:02}{bban}")
        }
        SemanticField::Sku => {
            let c1 = (b'A' + rng.random_range(0..26)) as char;
            let c2 = (b'A' + rng.random_range(0..26)) as char;
            format!("{c1}{c2}-{:04}", rng.random_range(1000..9999))
        }
    };

    CellValue::String(s)
}
