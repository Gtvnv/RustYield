use std::sync::Arc;

use rustyield::app::{criar_router, AppState};
use rustyield::config::Config;
use rustyield::repository::{criar_pool, executar_migracoes, RepositorioPg};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    // Falha de configuração encerra o processo antes de abrir a porta.
    let config = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Erro de configuração: {e}");
            std::process::exit(1);
        }
    };

    let pool = match criar_pool(&config.database_url).await {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Erro ao conectar ao banco de dados: {e}");
            std::process::exit(1);
        }
    };

    if let Err(e) = executar_migracoes(&pool).await {
        eprintln!("Erro ao executar as migrações: {e}");
        std::process::exit(1);
    }

    let porta = config.port;
    let state = AppState::new(Arc::new(RepositorioPg::new(pool)), config);
    let router = criar_router(state);

    let listener = match tokio::net::TcpListener::bind(("0.0.0.0", porta)).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Erro ao abrir a porta {porta}: {e}");
            std::process::exit(1);
        }
    };

    tracing::info!(porta, "RustYield escutando");
    if let Err(e) = axum::serve(listener, router).await {
        eprintln!("Erro no servidor: {e}");
        std::process::exit(1);
    }
}
