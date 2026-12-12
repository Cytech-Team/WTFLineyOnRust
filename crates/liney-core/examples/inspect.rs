use liney_core::{AppPaths, line_api, session};

#[tokio::main]
async fn main() {
    let paths = AppPaths::discover().expect("paths");
    let client = session::restore(&paths)
        .await
        .expect("restore")
        .expect("session");
    match line_api::fetch_chats(&client).await {
        Ok(chats) => {
            for chat in chats {
                println!(
                    "{} | {} | {:?} | {} | unread={}",
                    chat.id, chat.name, chat.kind, chat.preview, chat.unread
                );
            }
        }
        Err(error) => println!("fetch_chats error: {error:?}"),
    }
}
