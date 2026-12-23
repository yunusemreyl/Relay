extern crate prost_build;

fn main() {
    prost_build::compile_protos(
        &[
            "proto/device_to_device_messages.proto",
            "proto/offline_wire_formats.proto",
            "proto/securegcm.proto",
            "proto/securemessage.proto",
            "proto/ukey.proto",
            "proto/wire_format.proto",
        ],
        &["proto"],
    )
    .unwrap();
}
