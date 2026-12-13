//! Locale identity shared by settings and the UI.

use serde::{Deserialize, Serialize};

macro_rules! languages {
    (
        $first:ident => $fp:literal
        $(, $variant:ident => $prefix:literal )*
        $(,)?
    ) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
        pub enum Language {
            #[default]
            $first,
            $( $variant, )*
        }

        impl Language {
            pub const ALL: [Language; [$( Language::$variant, )* Language::$first ].len()] =
                [ $( Language::$variant, )* Language::$first ];

            pub fn from_locale(locale: &str) -> Option<Self> {
                let prefix = locale.split(['-', '_', '.']).next()?;
                Some(match prefix {
                    $fp => Language::$first,
                    $( $prefix => Language::$variant, )*
                    _ => return None,
                })
            }
        }
    };
}

languages! {
    Ar => "ar",
    Be => "be",
    De => "de",
    En => "en",
    Es => "es",
    Fr => "fr",
    Hi => "hi",
    Ja => "ja",
    Pl => "pl",
    PtBr => "pt",
    Ru => "ru",
    Sv => "sv",
    Uk => "uk",
    ZhCn => "zh",
}
