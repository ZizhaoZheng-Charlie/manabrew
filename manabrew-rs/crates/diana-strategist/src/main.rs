use std::net::SocketAddr;

use diana_strategist::{http::build_router, StrategistConfig};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("diana_strategist=info")),
        )
        .init();
    let config = StrategistConfig::from_env();
    let addr: SocketAddr = format!("{}:{}", config.host, config.port).parse()?;
    let app = build_router(config);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("diana-strategist listening on {addr}");
    axum::serve(listener, app.into_make_service()).await?;
    Ok(())
}
