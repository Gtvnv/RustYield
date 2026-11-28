mod common;

use common::*;
use proptest::prelude::*;
use rustyield::validation::money::{formatar_monetario, parse_formatado};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    // Feature: rust-investment-portfolio, Property 13: Round-trip de formatação e interpretação monetária
    // **Validates: Requirements 12.6, 13.4, 13.5**
    #[test]
    fn round_trip_monetario(v in decimal_monetario()) {
        let texto = formatar_monetario(v);
        let lido = parse_formatado(&texto);
        prop_assert_eq!(lido, Ok(v), "texto {:?}", texto);
        prop_assert_eq!(formatar_monetario(lido.unwrap()), texto);
    }
}
