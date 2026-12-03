//! The same tokio runtime and a TCP read with no iroh, so the probe's size minus this one's is
//! roughly what iroh adds.

#[tokio::main]
async fn main() -> std::io::Result<()> {
    use tokio::io::AsyncReadExt;
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:1".into());
    let mut stream = tokio::net::TcpStream::connect(addr).await?;
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).await?;
    println!("{}", buf.len());
    Ok(())
}
