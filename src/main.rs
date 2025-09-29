
use derived_rules_grpc::{pb, RuleEngineSvc};
use tonic::transport::Server;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let addr = "0.0.0.0:50051".parse()?;
    println!("RuleEngine gRPC listening on {}", addr);
    Server::builder()
        .add_service(pb::rule_engine_server::RuleEngineServer::new(RuleEngineSvc))
        .serve(addr)
        .await?;
    Ok(())
}
