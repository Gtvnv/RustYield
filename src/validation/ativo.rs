//! Validação de formulário de ativo.

use chrono::{NaiveDate, Utc};
use rust_decimal::Decimal;
use uuid::Uuid;

use super::money::{parse_campo_formulario, parse_quantidade, ErroParse, CASAS_MONETARIAS};
use crate::error::ErrosValidacao;
use crate::models::{AtivoFormInput, AtivoValidado, TipoAtivo};

pub const NOME_MAX: usize = 100;

pub const MSG_NOME_DUPLICADO: &str = "Já existe um ativo com este nome na sua carteira";
const MSG_NOME_OBRIGATORIO: &str = "O nome é obrigatório";
const MSG_NOME_LONGO: &str = "O nome deve ter no máximo 100 caracteres";
const MSG_TIPO: &str = "Selecione um tipo de ativo válido";
const MSG_QUANTIDADE_FAIXA: &str =
    "A quantidade deve ser maior que 0 e no máximo 999.999.999,99999999";
const MSG_PRECO_FAIXA: &str = "O preço médio deve estar entre 0,01 e 999.999.999,99";
const MSG_VALOR_FAIXA: &str = "O valor atual deve estar entre 0,01 e 999.999.999,99";
const MSG_DATA_OBRIGATORIA: &str = "A data de aquisição é obrigatória";
const MSG_DATA_INVALIDA: &str = "Informe uma data de aquisição válida";
const MSG_DATA_FUTURA: &str = "A data de aquisição não pode ser posterior à data atual";

/// Nome (e identificador) de um ativo já existente na carteira do usuário.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NomeAtivoExistente {
    pub id: Uuid,
    pub nome: String,
}

/// Chave de comparação de nomes: trim + minúsculas.
pub fn normalizar_nome(nome: &str) -> String {
    nome.trim().to_lowercase()
}

/// Valida o formulário usando a data atual (UTC) como limite da data de aquisição.
/// `id_editado` é o id do ativo em edição (`None` na criação); o próprio registro
/// é ignorado na checagem de duplicidade.
pub fn validar_ativo(
    input: &AtivoFormInput,
    ativos_existentes: &[NomeAtivoExistente],
    id_editado: Option<Uuid>,
) -> Result<AtivoValidado, ErrosValidacao> {
    validar_ativo_em(
        input,
        ativos_existentes,
        id_editado,
        Utc::now().date_naive(),
    )
}

/// Como `validar_ativo`, com a data atual informada (útil em testes).
pub fn validar_ativo_em(
    input: &AtivoFormInput,
    ativos_existentes: &[NomeAtivoExistente],
    id_editado: Option<Uuid>,
    hoje: NaiveDate,
) -> Result<AtivoValidado, ErrosValidacao> {
    let mut erros = ErrosValidacao::novo();

    // Nome
    let nome = input.nome.trim();
    let mut nome_ok = false;
    if nome.is_empty() {
        erros.adicionar("nome", MSG_NOME_OBRIGATORIO);
    } else if nome.chars().count() > NOME_MAX {
        erros.adicionar("nome", MSG_NOME_LONGO);
    } else {
        nome_ok = true;
    }
    if nome_ok {
        let chave = normalizar_nome(nome);
        let duplicado = ativos_existentes
            .iter()
            .any(|a| Some(a.id) != id_editado && normalizar_nome(&a.nome) == chave);
        if duplicado {
            erros.adicionar("nome", MSG_NOME_DUPLICADO);
            nome_ok = false;
        }
    }

    // Tipo
    let tipo = input.tipo.trim().parse::<TipoAtivo>().ok();
    if tipo.is_none() {
        erros.adicionar("tipo", MSG_TIPO);
    }

    // Quantidade
    let quantidade = match parse_quantidade(&input.quantidade) {
        Ok(q) if q > Decimal::ZERO && q <= quantidade_maxima() => Some(q),
        Ok(_) | Err(ErroParse::Negativo) | Err(ErroParse::ForaDaFaixa) => {
            erros.adicionar("quantidade", MSG_QUANTIDADE_FAIXA);
            None
        }
        Err(e) => {
            erros.adicionar("quantidade", e.mensagem());
            None
        }
    };

    // Preço médio
    let preco_medio = valida_monetario(
        &input.preco_medio,
        "preco_medio",
        MSG_PRECO_FAIXA,
        &mut erros,
    );

    // Valor atual (opcional: vazio = indisponível)
    let valor_atual_informado = !input.valor_atual.trim().is_empty();
    let valor_atual = if valor_atual_informado {
        valida_monetario(
            &input.valor_atual,
            "valor_atual",
            MSG_VALOR_FAIXA,
            &mut erros,
        )
    } else {
        None
    };

    // Data de aquisição
    let data = {
        let texto = input.data_aquisicao.trim();
        if texto.is_empty() {
            erros.adicionar("data_aquisicao", MSG_DATA_OBRIGATORIA);
            None
        } else {
            match parse_data(texto) {
                None => {
                    erros.adicionar("data_aquisicao", MSG_DATA_INVALIDA);
                    None
                }
                Some(d) if d > hoje => {
                    erros.adicionar("data_aquisicao", MSG_DATA_FUTURA);
                    None
                }
                Some(d) => Some(d),
            }
        }
    };

    if !erros.is_empty() {
        return Err(erros);
    }
    match (nome_ok, tipo, quantidade, preco_medio, data) {
        (true, Some(tipo), Some(quantidade), Some(preco_medio), Some(data_aquisicao)) => {
            Ok(AtivoValidado {
                nome: nome.to_string(),
                tipo,
                quantidade,
                preco_medio,
                valor_atual,
                data_aquisicao,
            })
        }
        // Inalcançável: qualquer falha acima já registrou erro.
        _ => Err(erros),
    }
}

/// Valida somente o valor atual (mesmas regras do formulário de ativo):
/// vazio = `None` (indisponível); caso contrário, entre 0,01 e 999.999.999,99.
pub fn validar_valor_atual(texto: &str) -> Result<Option<Decimal>, String> {
    if texto.trim().is_empty() {
        return Ok(None);
    }
    let mut erros = ErrosValidacao::novo();
    let v = valida_monetario(texto, "valor_atual", MSG_VALOR_FAIXA, &mut erros);
    match v {
        Some(v) => Ok(Some(v)),
        None => Err(erros
            .mensagem_do_campo("valor_atual")
            .unwrap_or(MSG_VALOR_FAIXA)
            .to_string()),
    }
}

fn quantidade_maxima() -> Decimal {
    Decimal::new(99_999_999_999_999_999, 8)
}

fn valida_monetario(
    texto: &str,
    campo: &'static str,
    msg_faixa: &str,
    erros: &mut ErrosValidacao,
) -> Option<Decimal> {
    match parse_campo_formulario(texto, CASAS_MONETARIAS) {
        Ok(v) if v >= Decimal::new(1, 2) => Some(v),
        Ok(_) | Err(ErroParse::Negativo) | Err(ErroParse::ForaDaFaixa) => {
            erros.adicionar(campo, msg_faixa);
            None
        }
        Err(e) => {
            erros.adicionar(campo, e.mensagem());
            None
        }
    }
}

/// Aceita `AAAA-MM-DD` (input type=date) e `DD/MM/AAAA`.
fn parse_data(texto: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(texto, "%Y-%m-%d")
        .or_else(|_| NaiveDate::parse_from_str(texto, "%d/%m/%Y"))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hoje() -> NaiveDate {
        NaiveDate::from_ymd_opt(2025, 6, 15).unwrap()
    }

    fn entrada() -> AtivoFormInput {
        AtivoFormInput {
            nome: "  PETR4 ".into(),
            tipo: "Acao".into(),
            quantidade: "10,5".into(),
            preco_medio: "30.25".into(),
            valor_atual: "".into(),
            data_aquisicao: "2025-01-10".into(),
        }
    }

    fn existente(nome: &str) -> NomeAtivoExistente {
        NomeAtivoExistente {
            id: Uuid::new_v4(),
            nome: nome.into(),
        }
    }

    #[test]
    fn normaliza_nome() {
        assert_eq!(normalizar_nome("  AbC  "), "abc");
    }

    #[test]
    fn entrada_valida_sem_valor_atual() {
        let v = validar_ativo_em(&entrada(), &[], None, hoje()).unwrap();
        assert_eq!(v.nome, "PETR4");
        assert_eq!(v.tipo, TipoAtivo::Acao);
        assert_eq!(v.valor_atual, None);
        assert_eq!(v.quantidade, "10.5".parse().unwrap());
    }

    #[test]
    fn valor_atual_informado() {
        let mut i = entrada();
        i.valor_atual = "0,01".into();
        let v = validar_ativo_em(&i, &[], None, hoje()).unwrap();
        assert_eq!(v.valor_atual, Some(Decimal::new(1, 2)));
    }

    #[test]
    fn acumula_todos_os_erros() {
        let i = AtivoFormInput {
            nome: "   ".into(),
            tipo: "x".into(),
            quantidade: "0".into(),
            preco_medio: "0".into(),
            valor_atual: "abc".into(),
            data_aquisicao: "2999-01-01".into(),
        };
        let e = validar_ativo_em(&i, &[], None, hoje()).unwrap_err();
        for c in [
            "nome",
            "tipo",
            "quantidade",
            "preco_medio",
            "valor_atual",
            "data_aquisicao",
        ] {
            assert!(e.mensagem_do_campo(c).is_some(), "faltou erro em {c}");
        }
        assert_eq!(e.0.len(), 6);
    }

    #[test]
    fn nome_limite_100() {
        let mut i = entrada();
        i.nome = "a".repeat(100);
        assert!(validar_ativo_em(&i, &[], None, hoje()).is_ok());
        i.nome = "a".repeat(101);
        let e = validar_ativo_em(&i, &[], None, hoje()).unwrap_err();
        assert_eq!(e.mensagem_do_campo("nome"), Some(MSG_NOME_LONGO));
    }

    #[test]
    fn quantidade_limites() {
        let mut i = entrada();
        i.quantidade = "999999999,99999999".into();
        assert!(validar_ativo_em(&i, &[], None, hoje()).is_ok());
        i.quantidade = "1000000000".into();
        assert_eq!(
            validar_ativo_em(&i, &[], None, hoje())
                .unwrap_err()
                .mensagem_do_campo("quantidade"),
            Some(MSG_QUANTIDADE_FAIXA)
        );
        i.quantidade = "1,123456789".into();
        let e = validar_ativo_em(&i, &[], None, hoje()).unwrap_err();
        assert!(e
            .mensagem_do_campo("quantidade")
            .unwrap()
            .contains("8 casas decimais"));
    }

    #[test]
    fn data_hoje_ok_e_futura_rejeitada() {
        let mut i = entrada();
        i.data_aquisicao = "2025-06-15".into();
        assert!(validar_ativo_em(&i, &[], None, hoje()).is_ok());
        i.data_aquisicao = "2025-06-16".into();
        assert!(validar_ativo_em(&i, &[], None, hoje()).is_err());
        i.data_aquisicao = "2025-02-30".into();
        assert_eq!(
            validar_ativo_em(&i, &[], None, hoje())
                .unwrap_err()
                .mensagem_do_campo("data_aquisicao"),
            Some(MSG_DATA_INVALIDA)
        );
    }

    #[test]
    fn duplicidade_ignora_caixa_espacos_e_proprio_registro() {
        let outro = existente("petr4");
        let e =
            validar_ativo_em(&entrada(), std::slice::from_ref(&outro), None, hoje()).unwrap_err();
        assert_eq!(e.mensagem_do_campo("nome"), Some(MSG_NOME_DUPLICADO));
        // Edição do próprio registro não conflita.
        assert!(validar_ativo_em(
            &entrada(),
            std::slice::from_ref(&outro),
            Some(outro.id),
            hoje()
        )
        .is_ok());
        // Edição com nome de outro registro conflita.
        assert!(validar_ativo_em(&entrada(), &[outro], Some(Uuid::new_v4()), hoje()).is_err());
    }
}
