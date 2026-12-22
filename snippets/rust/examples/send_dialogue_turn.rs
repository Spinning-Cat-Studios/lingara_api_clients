use lingara::Client;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::builder()
        .client_credentials(std::env::var("LINGARA_CLIENT_ID")?, std::env::var("LINGARA_CLIENT_SECRET")?)
        .build()?;
    let mut history = Vec::new();

    // lingara:begin sendDialogueTurn
    use std::num::NonZeroU8;

    use lingara::models::{DialogueEntry, DialogueNpc, DialogueNpcPersona, DialogueTurnRequest, Pedagogy, SendDialogueTurnEvent, Speaker};

    // One turn: at most 12 history entries, each and the line at most 500
    // characters. A turn is never retried, since each attempt spends NPC cells.
    let line = "饺子多少钱？";
    let request: DialogueTurnRequest = DialogueTurnRequest::builder()
        .npc(
            DialogueNpc::builder()
                .name("Auntie Lin")
                .persona("a street-food vendor who likes to haggle".parse::<DialogueNpcPersona>()?),
        )
        .source_lang("en")
        .target_lang("zh")
        .level(NonZeroU8::new(3).ok_or("level")?)
        .line(line)
        .history(history.clone())
        .pedagogy(Pedagogy::Subtle)
        .try_into()?;
    let mut turn = client.send_dialogue_turn(&request).await?;
    let mut reply = String::new();
    while let Some(event) = turn.next().await {
        if let SendDialogueTurnEvent::Delta(delta) = event? {
            print!("{}", delta.text);
            reply.push_str(&delta.text);
        }
    }
    // Send the reply back next turn, cut to its first 500 characters.
    let npc: String = reply.chars().take(500).collect();
    history.push(DialogueEntry::builder().speaker(Speaker::Player).text(line).try_into()?);
    history.push(DialogueEntry::builder().speaker(Speaker::Npc).text(npc.as_str()).try_into()?);
    if history.len() > 12 {
        history.drain(..history.len() - 12);
    }
    // lingara:end
    Ok(())
}
