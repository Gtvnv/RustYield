//! Testes unitários das fórmulas da carteira.
//! Validates: Requirements 12.1, 8.1, 8.2, 8.3, 8.6, 8.8

use chrono::{NaiveDate, Utc};
use rust_decimal::Decimal;
use rustyield::finance::calcular_resumo;
use rustyield::models::{Ativo, TipoAtivo};
use uuid::Uuid;

fn dec(s: &str) -> Decimal {
    s.parse().unwrap()
}

fn ativo(tipo: TipoAtivo, qtd: &str, pm: &str, atual: Option<&str>) -> Ativo {
    Ativo {
        id: Uuid::new_v4(),
        user_id: Uuid::nil(),
        nome: "ativo".into(),
        tipo,
        quantidade: dec(qtd),
        preco_medio: dec(pm),
        valor_atual: atual.map(dec),
        data_aquisicao: NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
        criado_em: Utc::now(),
        atualizado_em: Utc::now(),
    }
}

#[test]
fn carteira_vazia_zera_todos_os_totais() {
    let r = calcular_resumo(&[]);
    assert_eq!(r.valor_total_investido, Decimal::ZERO);
    assert_eq!(r.valor_total_atual, Decimal::ZERO);
    assert_eq!(r.resultado_absoluto, Decimal::ZERO);
    assert_eq!(r.resultado_percentual, None);
    assert!(r.totais_por_tipo.is_empty());
    assert!(r.ativos_sem_valor_atual.is_empty());
}

#[test]
fn valor_total_investido_um_ativo() {
    let r = calcular_resumo(&[ativo(TipoAtivo::Acao, "2.5", "10.00", Some("12.00"))]);
    assert_eq!(r.valor_total_investido, dec("25.00"));
}

#[test]
fn valor_total_investido_soma_varios_ativos_inclusive_sem_valor_atual() {
    let r = calcular_resumo(&[
        ativo(TipoAtivo::Acao, "10", "10", Some("12")),
        ativo(TipoAtivo::Fii, "2", "50", Some("40")),
        ativo(TipoAtivo::Cripto, "0.5", "100", None),
    ]);
    assert_eq!(r.valor_total_investido, dec("250"));
}

#[test]
fn valor_total_atual_um_ativo() {
    let r = calcular_resumo(&[ativo(TipoAtivo::Acao, "2.5", "10.00", Some("12.00"))]);
    assert_eq!(r.valor_total_atual, dec("30.00"));
}

#[test]
fn valor_total_atual_soma_tipos_diferentes() {
    let r = calcular_resumo(&[
        ativo(TipoAtivo::Acao, "10", "10", Some("12")),
        ativo(TipoAtivo::Fii, "2", "50", Some("40")),
        ativo(TipoAtivo::RendaFixa, "1", "1000", Some("1100")),
    ]);
    assert_eq!(r.valor_total_atual, dec("1300"));
}

#[test]
fn valor_total_atual_ignora_ativo_sem_valor_atual() {
    let sem = ativo(TipoAtivo::Etf, "3", "100", None);
    let id = sem.id;
    let r = calcular_resumo(&[ativo(TipoAtivo::Acao, "1", "10", Some("15")), sem]);
    assert_eq!(r.valor_total_atual, dec("15"));
    assert_eq!(r.valor_total_investido, dec("310"));
    assert_eq!(r.ativos_sem_valor_atual, vec![id]);
}

#[test]
fn resultado_positivo_absoluto_e_percentual() {
    let r = calcular_resumo(&[ativo(TipoAtivo::Acao, "10", "10", Some("15"))]);
    assert_eq!(r.resultado_absoluto, dec("50"));
    assert_eq!(r.resultado_percentual, Some(dec("50")));
}

#[test]
fn resultado_negativo_absoluto_e_percentual() {
    let r = calcular_resumo(&[ativo(TipoAtivo::Acao, "10", "10", Some("7.5"))]);
    assert_eq!(r.resultado_absoluto, dec("-25"));
    assert_eq!(r.resultado_percentual, Some(dec("-25")));
}

#[test]
fn resultado_com_ativo_sem_valor_atual_conta_investido_sem_atual() {
    let r = calcular_resumo(&[ativo(TipoAtivo::Cripto, "1", "100", None)]);
    assert_eq!(r.valor_total_investido, dec("100"));
    assert_eq!(r.valor_total_atual, Decimal::ZERO);
    assert_eq!(r.resultado_absoluto, dec("-100"));
    assert_eq!(r.resultado_percentual, Some(dec("-100")));
    assert!(r.totais_por_tipo.is_empty());
}

#[test]
fn total_por_tipo_um_ativo() {
    let r = calcular_resumo(&[ativo(TipoAtivo::Fii, "4", "10", Some("11"))]);
    assert_eq!(r.totais_por_tipo.len(), 1);
    assert_eq!(r.totais_por_tipo[&TipoAtivo::Fii], dec("44"));
}

#[test]
fn total_por_tipo_agrupa_tipos_diferentes() {
    let r = calcular_resumo(&[
        ativo(TipoAtivo::Acao, "10", "10", Some("12")),
        ativo(TipoAtivo::Acao, "1", "5", Some("8")),
        ativo(TipoAtivo::Fii, "2", "50", Some("40")),
        ativo(TipoAtivo::Cripto, "1", "100", None),
    ]);
    assert_eq!(r.totais_por_tipo.len(), 2);
    assert_eq!(r.totais_por_tipo[&TipoAtivo::Acao], dec("128"));
    assert_eq!(r.totais_por_tipo[&TipoAtivo::Fii], dec("80"));
    assert!(!r.totais_por_tipo.contains_key(&TipoAtivo::Cripto));
}
