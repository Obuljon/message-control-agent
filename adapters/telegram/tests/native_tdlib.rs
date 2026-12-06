#![cfg(feature = "native-tdlib")]

use std::path::PathBuf;
use std::time::Duration;

use wall_e_adapter_telegram::{NativeTdJsonTransport, NativeTdJsonTransportConfig};

#[tokio::test]
#[ignore = "requires the official source-built tdjson library"]
async fn verifies_real_tdjson_client_without_authentication() {
    let library_path = std::env::var_os("WALLE_TDLIB_LIBRARY")
        .map(PathBuf::from)
        .expect("WALLE_TDLIB_LIBRARY must point to the source-built tdjson library");
    let session_root = std::env::var_os("WALLE_TDLIB_SESSION_ROOT")
        .map(PathBuf::from)
        .expect("WALLE_TDLIB_SESSION_ROOT must point to a disposable session directory");
    let transport = NativeTdJsonTransport::new(NativeTdJsonTransportConfig {
        library_path,
        session_root,
        request_timeout: Duration::from_secs(10),
        queue_capacity: 32,
    })
    .expect("the official tdjson library should load and resolve all required symbols");

    let verification = transport
        .verify_native_client()
        .await
        .expect("TDLib should answer the offline getOption version request");
    assert!(!verification.tdlib_version.is_empty());
    transport.shutdown().await.expect("native transport shutdown should be graceful");
}
