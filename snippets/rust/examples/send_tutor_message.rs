use lingara::Client;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::builder()
        .client_credentials(std::env::var("LINGARA_CLIENT_ID")?, std::env::var("LINGARA_CLIENT_SECRET")?)
        .build()?;

    // lingara:begin sendTutorMessage
    use lingara::models::{SendTutorMessageEvent, TutorTurnRequest};

    let request: TutorTurnRequest =
        TutorTurnRequest::builder().message("你好！我想点一杯茶。").source_lang("en").target_lang("zh").try_into()?;
    let mut reply = client.send_tutor_message(&request).await?;
    while let Some(event) = reply.next().await {
        if let SendTutorMessageEvent::Delta(delta) = event? {
            print!("{}", delta.text);
        }
    }
    // lingara:end
    Ok(())
}
