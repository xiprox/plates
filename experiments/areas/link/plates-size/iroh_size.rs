// Size probe only, built into a copy of Plates by measure.sh: binds an iroh endpoint with mDNS
// and prints a ticket, so the linker keeps what Plates' link would use.
pub fn run() {
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("runtime");
    rt.block_on(async {
        let ep = iroh::Endpoint::builder(iroh::endpoint::presets::N0)
            .alpns(vec![b"plates/link/0".to_vec()])
            .bind()
            .await
            .expect("bind");
        let mdns = iroh_mdns_address_lookup::MdnsAddressLookup::builder().build(ep.id()).expect("mdns");
        ep.address_lookup().expect("lookup").add(mdns);
        ep.online().await;
        println!("{}", iroh_tickets::endpoint::EndpointTicket::new(ep.addr()));
        if let Some(inc) = ep.accept().await {
            if let Ok(conn) = inc.await {
                if let Ok(mut s) = conn.open_uni().await {
                    let _ = s.write_all(b"hi").await;
                }
            }
        }
    });
}
