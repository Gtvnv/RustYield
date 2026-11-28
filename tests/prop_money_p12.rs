mod common;
use common::*;
use proptest::prelude::*;
use rust_decimal::Decimal;
use rustyield::validation::money::formatar_monetario;

/// Texto esperado a partir de centavos inteiros, calculado de forma independente.
fn esperado(centavos: i64) -> String {
    let inteiros = (centavos / 100).to_string();
    let mut agrupado = String::new();
    for (i, c) in inteiros.chars().enumerate() {
        if i > 0 && (inteiros.len() - i).is_multiple_of(3) {
            agrupado.push('.');
        }
        agrupado.push(c);
    }
    format!("R$ {},{:02}", agrupado, centavos % 100)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    // Feature: rust-investment-portfolio, Property 12: Formatação monetária produz o padrão brasileiro
    // **Validates: Requirements 8.7, 13.3, 9.9**
    #[test]
    fn formata_padrao_brasileiro(centavos in 0..=MAX_CENTAVOS) {
        let v = Decimal::new(centavos, 2);
        let s = formatar_monetario(v);
        prop_assert!(s.starts_with("R$ "), "{:?}", s);
        let corpo = &s[3..];
        let (inteiros, cent) = corpo.rsplit_once(',').expect("vírgula decimal");
        prop_assert_eq!(cent.len(), 2);
        prop_assert!(cent.chars().all(|c| c.is_ascii_digit()));
        prop_assert!(!inteiros.contains(','));
        let grupos: Vec<&str> = inteiros.split('.').collect();
        prop_assert!(!grupos[0].is_empty() && grupos[0].len() <= 3);
        prop_assert!(grupos[1..].iter().all(|g| g.len() == 3));
        prop_assert!(grupos.iter().all(|g| g.chars().all(|c| c.is_ascii_digit())));
        prop_assert_eq!(s, esperado(centavos));
    }

    // Feature: rust-investment-portfolio, Property 12: Formatação monetária produz o padrão brasileiro
    // **Validates: Requirements 8.7, 13.3, 9.9**
    #[test]
    fn arredonda_meio_para_cima(milesimos in 0..=(MAX_CENTAVOS * 10 + 9)) {
        let v = Decimal::new(milesimos, 3);
        let centavos = (milesimos + 5) / 10;
        prop_assert_eq!(formatar_monetario(v), esperado(centavos));
    }
}
