//! Structs de domínio (Usuario, Ativo, TipoAtivo, etc.).

use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::Deserialize;
use uuid::Uuid;

/// Categoria de um ativo. `Ord` permite usá-lo como chave de `BTreeMap`
/// (a ordem segue a declaração das variantes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TipoAtivo {
    Acao,
    Fii,
    RendaFixa,
    Cripto,
    Etf,
    Outro,
}

impl TipoAtivo {
    /// Todos os valores, na ordem de declaração.
    pub const TODOS: [TipoAtivo; 6] = [
        TipoAtivo::Acao,
        TipoAtivo::Fii,
        TipoAtivo::RendaFixa,
        TipoAtivo::Cripto,
        TipoAtivo::Etf,
        TipoAtivo::Outro,
    ];

    /// Texto persistido/exibido: Acao, FII, RendaFixa, Cripto, ETF, Outro.
    pub const fn como_texto(self) -> &'static str {
        match self {
            TipoAtivo::Acao => "Acao",
            TipoAtivo::Fii => "FII",
            TipoAtivo::RendaFixa => "RendaFixa",
            TipoAtivo::Cripto => "Cripto",
            TipoAtivo::Etf => "ETF",
            TipoAtivo::Outro => "Outro",
        }
    }

    pub fn todos() -> &'static [TipoAtivo] {
        &Self::TODOS
    }
}

impl fmt::Display for TipoAtivo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.como_texto())
    }
}

/// Erro ao converter texto em `TipoAtivo`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipoAtivoInvalido;

impl fmt::Display for TipoAtivoInvalido {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("tipo de ativo inválido")
    }
}

impl std::error::Error for TipoAtivoInvalido {}

impl FromStr for TipoAtivo {
    type Err = TipoAtivoInvalido;

    /// Conversão exata (sensível a maiúsculas) a partir do texto canônico.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::TODOS
            .iter()
            .copied()
            .find(|t| t.como_texto() == s)
            .ok_or(TipoAtivoInvalido)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Usuario {
    pub id: Uuid,
    pub nome_usuario: String,
    pub senha_hash: String,
    pub criado_em: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NovoUsuario {
    pub nome_usuario: String,
    pub senha_hash: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ativo {
    pub id: Uuid,
    pub user_id: Uuid,
    pub nome: String,
    pub tipo: TipoAtivo,
    /// Até 8 casas decimais.
    pub quantidade: Decimal,
    /// Até 2 casas decimais.
    pub preco_medio: Decimal,
    /// `None` = valor atual indisponível.
    pub valor_atual: Option<Decimal>,
    pub data_aquisicao: NaiveDate,
    pub criado_em: DateTime<Utc>,
    pub atualizado_em: DateTime<Utc>,
}

/// Dados de um ativo validados, prontos para inserção.
#[derive(Debug, Clone, PartialEq)]
pub struct NovoAtivo {
    pub user_id: Uuid,
    pub nome: String,
    pub tipo: TipoAtivo,
    pub quantidade: Decimal,
    pub preco_medio: Decimal,
    pub valor_atual: Option<Decimal>,
    pub data_aquisicao: NaiveDate,
}

/// Saída de `validar_ativo`: dados validados, ainda sem dono.
#[derive(Debug, Clone, PartialEq)]
pub struct AtivoValidado {
    pub nome: String,
    pub tipo: TipoAtivo,
    pub quantidade: Decimal,
    pub preco_medio: Decimal,
    pub valor_atual: Option<Decimal>,
    pub data_aquisicao: NaiveDate,
}

impl AtivoValidado {
    pub fn para_novo(self, user_id: Uuid) -> NovoAtivo {
        NovoAtivo {
            user_id,
            nome: self.nome,
            tipo: self.tipo,
            quantidade: self.quantidade,
            preco_medio: self.preco_medio,
            valor_atual: self.valor_atual,
            data_aquisicao: self.data_aquisicao,
        }
    }
}

/// Ativo com os resultados calculados para exibição.
#[derive(Debug, Clone, PartialEq)]
pub struct AtivoComResultado {
    pub ativo: Ativo,
    /// quantidade * preco_medio
    pub valor_investido: Decimal,
    /// quantidade * valor_atual; `None` quando indisponível.
    pub valor_atual_total: Option<Decimal>,
    pub resultado_absoluto: Option<Decimal>,
    /// `None` quando indisponível ou investido == 0.
    pub resultado_percentual: Option<Decimal>,
}

/// Campos brutos do formulário de ativo (texto, antes da validação).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AtivoFormInput {
    #[serde(default)]
    pub nome: String,
    #[serde(default)]
    pub tipo: String,
    #[serde(default)]
    pub quantidade: String,
    #[serde(default)]
    pub preco_medio: String,
    #[serde(default)]
    pub valor_atual: String,
    #[serde(default)]
    pub data_aquisicao: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NovoUsuarioInput {
    #[serde(default)]
    pub nome_usuario: String,
    #[serde(default)]
    pub senha: String,
    #[serde(default)]
    pub confirmacao_senha: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct LoginInput {
    #[serde(default)]
    pub nome_usuario: String,
    #[serde(default)]
    pub senha: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn tipo_ativo_roundtrip_texto() {
        for t in TipoAtivo::todos() {
            assert_eq!(t.como_texto().parse::<TipoAtivo>().unwrap(), *t);
            assert_eq!(t.to_string(), t.como_texto());
        }
        assert_eq!(TipoAtivo::Fii.como_texto(), "FII");
        assert_eq!(TipoAtivo::Etf.como_texto(), "ETF");
        assert!("fii".parse::<TipoAtivo>().is_err());
        assert!("".parse::<TipoAtivo>().is_err());
    }

    #[test]
    fn tipo_ativo_serve_de_chave_ordenada() {
        let mut m = BTreeMap::new();
        for t in TipoAtivo::TODOS.iter().rev() {
            m.insert(*t, 1);
        }
        let chaves: Vec<_> = m.keys().copied().collect();
        assert_eq!(chaves, TipoAtivo::TODOS.to_vec());
    }
}
