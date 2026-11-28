mod common;

use proptest::prelude::*;
use rust_decimal::Decimal;
use rustyield::finance::calcular_resumo;
use rustyield::models::Ativo;

/// Lista de ativos em que cada item pode ter quantidade ou preço médio zerados
/// (≈ 1 em 3 itens), para exercitar investido zero (inclusive carteira vazia).
fn lista_com_zeros() -> impl Strategy<Value = Vec<Ativo>> {
    let item = (common::ativo(), 0u8..6).prop_map(|(mut a, modo)| {
        match modo {
            0 => a.quantidade = Decimal::ZERO,
            1 => a.preco_medio = Decimal::ZERO,
            _ => {}
        }
        a
    });
    proptest::collection::vec(item, 0..=20)
}

/// Lista em que todos os ativos têm investido zero.
fn lista_toda_zerada() -> impl Strategy<Value = Vec<Ativo>> {
    let item = (common::ativo(), any::<bool>()).prop_map(|(mut a, qtd)| {
        if qtd {
            a.quantidade = Decimal::ZERO;
        } else {
            a.preco_medio = Decimal::ZERO;
        }
        a
    });
    proptest::collection::vec(item, 0..=10)
}

fn verifica(ativos: &[Ativo]) -> Result<(), TestCaseError> {
    let r = calcular_resumo(ativos);
    if r.valor_total_investido > Decimal::ZERO {
        prop_assert_eq!(
            r.resultado_percentual,
            Some(r.resultado_absoluto / r.valor_total_investido * Decimal::ONE_HUNDRED)
        );
    } else {
        prop_assert_eq!(r.valor_total_investido, Decimal::ZERO);
        prop_assert_eq!(r.resultado_percentual, None);
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    // Feature: rust-investment-portfolio, Property 4: Resultado percentual é definido apenas quando o investido é positivo
    // **Validates: Requirements 8.4, 8.5**
    #[test]
    fn p4_percentual_definido_apenas_com_investido_positivo(ativos in lista_com_zeros()) {
        verifica(&ativos)?;
    }

    // Feature: rust-investment-portfolio, Property 4: Resultado percentual é definido apenas quando o investido é positivo
    // **Validates: Requirements 8.4, 8.5**
    #[test]
    fn p4_investido_zero_nao_define_percentual(ativos in lista_toda_zerada()) {
        let r = calcular_resumo(&ativos);
        prop_assert_eq!(r.valor_total_investido, Decimal::ZERO);
        prop_assert_eq!(r.resultado_percentual, None);
    }

    // Feature: rust-investment-portfolio, Property 4: Resultado percentual é definido apenas quando o investido é positivo
    // **Validates: Requirements 8.4, 8.5**
    #[test]
    fn p4_listas_arbitrarias(ativos in common::lista_ativos()) {
        verifica(&ativos)?;
    }
}
