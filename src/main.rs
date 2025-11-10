#[tokio::main]
async fn main() -> anyhow::Result<()> {
    cw::run().await
}
