//! Trait Repositorio e implementação SQLx.
//!
//! Todas as consultas usam bind parameters (sem interpolação de texto) e toda
//! operação sobre `ativos` filtra por `user_id`, isolando carteiras na camada
//! de dados (Requirements 11.2, 11.3, 11.4).

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use sqlx::postgres::{PgPool, PgPoolOptions};
use thiserror::Error;
use uuid::Uuid;

use crate::error::AppError;
use crate::models::{Ativo, AtivoValidado, NovoAtivo, NovoUsuario, TipoAtivo, Usuario};

/// Nome do índice único de `usuarios` (LOWER(nome_usuario)).
const UNICO_USUARIO: &str = "usuarios_nome_usuario_lower_idx";
/// Nome da restrição única de `ativos` (user_id, nome_normalizado).
const UNICO_ATIVO: &str = "ativos_user_id_nome_normalizado_key";

/// Erro da camada de persistência.
#[derive(Debug, Error)]
pub enum RepoError {
    #[error("nome de usuário já existe")]
    NomeUsuarioDuplicado,
    #[error("nome de ativo já existe para o usuário")]
    NomeAtivoDuplicado,
    /// Detalhe técnico: apenas para log.
    #[error("erro interno: {0}")]
    Interno(String),
}

impl From<sqlx::Error> for RepoError {
    fn from(e: sqlx::Error) -> Self {
        if let sqlx::Error::Database(db) = &e {
            if db.is_unique_violation() {
                match db.constraint() {
                    Some(UNICO_USUARIO) => return RepoError::NomeUsuarioDuplicado,
                    Some(UNICO_ATIVO) => return RepoError::NomeAtivoDuplicado,
                    _ => {}
                }
            }
        }
        RepoError::Interno(e.to_string())
    }
}

impl From<RepoError> for AppError {
    fn from(e: RepoError) -> Self {
        AppError::Interno(e.to_string())
    }
}

#[async_trait]
pub trait Repositorio: Send + Sync {
    async fn criar_usuario(&self, novo: NovoUsuario) -> Result<Usuario, RepoError>;
    /// Busca sem diferenciar maiúsculas de minúsculas.
    async fn buscar_usuario_por_nome(&self, nome: &str) -> Result<Option<Usuario>, RepoError>;
    /// Busca o usuário pelo id (usado para exibir o nome no Dashboard).
    async fn buscar_usuario_por_id(&self, id: Uuid) -> Result<Option<Usuario>, RepoError>;

    async fn criar_ativo(&self, ativo: NovoAtivo) -> Result<Ativo, RepoError>;
    async fn listar_ativos_do_usuario(&self, user_id: Uuid) -> Result<Vec<Ativo>, RepoError>;
    async fn buscar_ativo(&self, id: Uuid, user_id: Uuid) -> Result<Option<Ativo>, RepoError>;
    /// Atualiza `atualizado_em` e preserva `criado_em`. Erro `Interno` se o
    /// ativo não existir para o usuário (o handler deve checar antes).
    async fn atualizar_ativo(
        &self,
        id: Uuid,
        user_id: Uuid,
        dados: AtivoValidado,
    ) -> Result<Ativo, RepoError>;
    /// `false` quando nenhuma linha foi afetada.
    async fn excluir_ativo(&self, id: Uuid, user_id: Uuid) -> Result<bool, RepoError>;
    async fn nomes_ativos_do_usuario(&self, user_id: Uuid) -> Result<Vec<String>, RepoError>;
}

/// Cria o pool de conexões PostgreSQL.
pub async fn criar_pool(database_url: &str) -> Result<PgPool, RepoError> {
    Ok(PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(std::time::Duration::from_secs(5))
        .connect(database_url)
        .await?)
}

/// Aplica as migrações de `./migrations`.
pub async fn executar_migracoes(pool: &PgPool) -> Result<(), RepoError> {
    sqlx::migrate!("./migrations")
        .run(pool)
        .await
        .map_err(|e| RepoError::Interno(e.to_string()))
}

/// Implementação do repositório sobre `PgPool`.
#[derive(Clone)]
pub struct RepositorioPg {
    pool: PgPool,
}

impl RepositorioPg {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct UsuarioRow {
    id: Uuid,
    nome_usuario: String,
    senha_hash: String,
    criado_em: DateTime<Utc>,
}

impl From<UsuarioRow> for Usuario {
    fn from(r: UsuarioRow) -> Self {
        Usuario {
            id: r.id,
            nome_usuario: r.nome_usuario,
            senha_hash: r.senha_hash,
            criado_em: r.criado_em,
        }
    }
}

#[derive(sqlx::FromRow)]
struct AtivoRow {
    id: Uuid,
    user_id: Uuid,
    nome: String,
    tipo: String,
    quantidade: Decimal,
    preco_medio: Decimal,
    valor_atual: Option<Decimal>,
    data_aquisicao: NaiveDate,
    criado_em: DateTime<Utc>,
    atualizado_em: DateTime<Utc>,
}

impl TryFrom<AtivoRow> for Ativo {
    type Error = RepoError;

    fn try_from(r: AtivoRow) -> Result<Self, RepoError> {
        let tipo = r.tipo.parse::<TipoAtivo>().map_err(|_| {
            RepoError::Interno(format!("tipo de ativo inválido no banco: {}", r.tipo))
        })?;
        Ok(Ativo {
            id: r.id,
            user_id: r.user_id,
            nome: r.nome,
            tipo,
            quantidade: r.quantidade,
            preco_medio: r.preco_medio,
            valor_atual: r.valor_atual,
            data_aquisicao: r.data_aquisicao,
            criado_em: r.criado_em,
            atualizado_em: r.atualizado_em,
        })
    }
}

const COLUNAS_ATIVO: &str = "id, user_id, nome, tipo, quantidade, preco_medio, valor_atual, \
                             data_aquisicao, criado_em, atualizado_em";

#[async_trait]
impl Repositorio for RepositorioPg {
    async fn criar_usuario(&self, novo: NovoUsuario) -> Result<Usuario, RepoError> {
        let row = sqlx::query_as::<_, UsuarioRow>(
            "INSERT INTO usuarios (nome_usuario, senha_hash) VALUES ($1, $2) \
             RETURNING id, nome_usuario, senha_hash, criado_em",
        )
        .bind(&novo.nome_usuario)
        .bind(&novo.senha_hash)
        .fetch_one(&self.pool)
        .await?;
        Ok(row.into())
    }

    async fn buscar_usuario_por_nome(&self, nome: &str) -> Result<Option<Usuario>, RepoError> {
        let row = sqlx::query_as::<_, UsuarioRow>(
            "SELECT id, nome_usuario, senha_hash, criado_em FROM usuarios \
             WHERE LOWER(nome_usuario) = LOWER($1)",
        )
        .bind(nome)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(Into::into))
    }

    async fn buscar_usuario_por_id(&self, id: Uuid) -> Result<Option<Usuario>, RepoError> {
        let row = sqlx::query_as::<_, UsuarioRow>(
            "SELECT id, nome_usuario, senha_hash, criado_em FROM usuarios WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(Into::into))
    }

    async fn criar_ativo(&self, ativo: NovoAtivo) -> Result<Ativo, RepoError> {
        let sql = format!(
            "INSERT INTO ativos (user_id, nome, tipo, quantidade, preco_medio, valor_atual, data_aquisicao) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING {COLUNAS_ATIVO}"
        );
        let row = sqlx::query_as::<_, AtivoRow>(&sql)
            .bind(ativo.user_id)
            .bind(&ativo.nome)
            .bind(ativo.tipo.como_texto())
            .bind(ativo.quantidade)
            .bind(ativo.preco_medio)
            .bind(ativo.valor_atual)
            .bind(ativo.data_aquisicao)
            .fetch_one(&self.pool)
            .await?;
        row.try_into()
    }

    async fn listar_ativos_do_usuario(&self, user_id: Uuid) -> Result<Vec<Ativo>, RepoError> {
        let sql =
            format!("SELECT {COLUNAS_ATIVO} FROM ativos WHERE user_id = $1 ORDER BY criado_em, id");
        let rows = sqlx::query_as::<_, AtivoRow>(&sql)
            .bind(user_id)
            .fetch_all(&self.pool)
            .await?;
        rows.into_iter().map(Ativo::try_from).collect()
    }

    async fn buscar_ativo(&self, id: Uuid, user_id: Uuid) -> Result<Option<Ativo>, RepoError> {
        let sql = format!("SELECT {COLUNAS_ATIVO} FROM ativos WHERE id = $1 AND user_id = $2");
        let row = sqlx::query_as::<_, AtivoRow>(&sql)
            .bind(id)
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?;
        row.map(Ativo::try_from).transpose()
    }

    async fn atualizar_ativo(
        &self,
        id: Uuid,
        user_id: Uuid,
        dados: AtivoValidado,
    ) -> Result<Ativo, RepoError> {
        let sql = format!(
            "UPDATE ativos SET nome = $3, tipo = $4, quantidade = $5, preco_medio = $6, \
             valor_atual = $7, data_aquisicao = $8, atualizado_em = NOW() \
             WHERE id = $1 AND user_id = $2 RETURNING {COLUNAS_ATIVO}"
        );
        let row = sqlx::query_as::<_, AtivoRow>(&sql)
            .bind(id)
            .bind(user_id)
            .bind(&dados.nome)
            .bind(dados.tipo.como_texto())
            .bind(dados.quantidade)
            .bind(dados.preco_medio)
            .bind(dados.valor_atual)
            .bind(dados.data_aquisicao)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| RepoError::Interno("ativo não encontrado para atualização".into()))?;
        row.try_into()
    }

    async fn excluir_ativo(&self, id: Uuid, user_id: Uuid) -> Result<bool, RepoError> {
        let r = sqlx::query("DELETE FROM ativos WHERE id = $1 AND user_id = $2")
            .bind(id)
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected() > 0)
    }

    async fn nomes_ativos_do_usuario(&self, user_id: Uuid) -> Result<Vec<String>, RepoError> {
        let nomes: Vec<(String,)> =
            sqlx::query_as("SELECT nome FROM ativos WHERE user_id = $1 ORDER BY nome")
                .bind(user_id)
                .fetch_all(&self.pool)
                .await?;
        Ok(nomes.into_iter().map(|(n,)| n).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Requer PostgreSQL: `DATABASE_URL=... cargo test repository -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn crud_contra_postgres_real() {
        let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
        let pool = criar_pool(&url).await.unwrap();
        executar_migracoes(&pool).await.unwrap();
        let repo = RepositorioPg::new(pool);

        let sufixo = Uuid::new_v4().simple().to_string();
        let nome_u = format!("Usr{sufixo}");
        let a = repo
            .criar_usuario(NovoUsuario {
                nome_usuario: nome_u.clone(),
                senha_hash: "h".into(),
            })
            .await
            .unwrap();
        let b = repo
            .criar_usuario(NovoUsuario {
                nome_usuario: format!("B{sufixo}"),
                senha_hash: "h".into(),
            })
            .await
            .unwrap();
        assert!(matches!(
            repo.criar_usuario(NovoUsuario {
                nome_usuario: nome_u.to_uppercase(),
                senha_hash: "h".into()
            })
            .await,
            Err(RepoError::NomeUsuarioDuplicado)
        ));
        assert_eq!(
            repo.buscar_usuario_por_nome(&nome_u.to_lowercase())
                .await
                .unwrap()
                .unwrap()
                .id,
            a.id
        );
        assert!(repo
            .buscar_usuario_por_nome("inexistente-xyz")
            .await
            .unwrap()
            .is_none());

        let novo = |uid| NovoAtivo {
            user_id: uid,
            nome: "PETR4".into(),
            tipo: TipoAtivo::Acao,
            quantidade: Decimal::new(1050, 2),
            preco_medio: Decimal::new(3550, 2),
            valor_atual: None,
            data_aquisicao: NaiveDate::from_ymd_opt(2024, 1, 2).unwrap(),
        };
        let ativo = repo.criar_ativo(novo(a.id)).await.unwrap();
        assert!(matches!(
            repo.criar_ativo(NovoAtivo {
                nome: " petr4 ".into(),
                ..novo(a.id)
            })
            .await,
            Err(RepoError::NomeAtivoDuplicado)
        ));
        // Mesmo nome para outro usuário é permitido.
        let do_b = repo.criar_ativo(novo(b.id)).await.unwrap();

        assert_eq!(
            repo.nomes_ativos_do_usuario(a.id).await.unwrap(),
            vec!["PETR4".to_string()]
        );
        assert_eq!(repo.listar_ativos_do_usuario(a.id).await.unwrap().len(), 1);
        assert!(repo.buscar_ativo(ativo.id, b.id).await.unwrap().is_none());
        assert_eq!(
            repo.buscar_ativo(ativo.id, a.id).await.unwrap().unwrap(),
            ativo
        );

        let dados = AtivoValidado {
            nome: "VALE3".into(),
            tipo: TipoAtivo::Etf,
            quantidade: Decimal::ONE,
            preco_medio: Decimal::TWO,
            valor_atual: Some(Decimal::TEN),
            data_aquisicao: NaiveDate::from_ymd_opt(2024, 2, 3).unwrap(),
        };
        // Usuário errado não atualiza nem exclui.
        assert!(repo
            .atualizar_ativo(ativo.id, b.id, dados.clone())
            .await
            .is_err());
        assert!(!repo.excluir_ativo(ativo.id, b.id).await.unwrap());
        let atual = repo.atualizar_ativo(ativo.id, a.id, dados).await.unwrap();
        assert_eq!(atual.nome, "VALE3");
        assert_eq!(atual.criado_em, ativo.criado_em);
        assert!(atual.atualizado_em > ativo.atualizado_em);

        assert!(repo.excluir_ativo(ativo.id, a.id).await.unwrap());
        assert!(!repo.excluir_ativo(ativo.id, a.id).await.unwrap());
        assert!(repo.buscar_ativo(do_b.id, b.id).await.unwrap().is_some());
    }
}
