use std::collections::{BTreeMap, HashMap};

use crate::providers::aws;
use crate::providers::MetadataProvider;
use anyhow::Context;
use mockito;

#[test]
fn test_aws_basic() {
    let ep = "/2021-01-03/meta-data/public-keys";
    let mut server = mockito::Server::new();
    let client = crate::retry::Client::try_new()
        .context("failed to create http client")
        .unwrap()
        .max_retries(0)
        .return_on_404(true)
        .mock_base_url(server.url());
    let provider = aws::AwsProvider { client };

    provider.fetch_ssh_keys().unwrap_err();

    server.mock("GET", ep).with_status(503).create();
    provider.fetch_ssh_keys().unwrap_err();

    server.mock("GET", ep).with_status(200).create();
    let v = provider.fetch_ssh_keys().unwrap();
    assert_eq!(v.len(), 0);

    server.mock("GET", ep).with_status(404).create();
    let v = provider.fetch_ssh_keys().unwrap();
    assert_eq!(v.len(), 0);

    server.reset();
    provider.fetch_ssh_keys().unwrap_err();
}

#[test]
fn test_aws_key_name_with_equals() {
    let mut server = mockito::Server::new();
    let client = crate::retry::Client::try_new()
        .context("failed to create http client")
        .unwrap()
        .max_retries(0)
        .return_on_404(true)
        .mock_base_url(server.url());
    let provider = aws::AwsProvider { client };

    // EC2 key pair names may contain '='
    server
        .mock("GET", "/2021-01-03/meta-data/public-keys")
        .with_status(200)
        .with_body("0=team=prod\n1=other")
        .create();
    server
        .mock("GET", "/2021-01-03/meta-data/public-keys/0/openssh-key")
        .with_status(200)
        .with_body("ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABgQCsXe6CfHl45kCIzMF92VhDf2NpBWUyS1+IiTtxm5a83mT9730Hb8xim7GYeJu47kiESw2DAN8vNJ/Irg0apZ217ah2rXXjPQuWYSXuEuap8yLBSjqw8exgqVj/kzW+YqmnHASxI13eoFDxTQQGzyqbqowvxu/5gQmDwBmNAa9bT809ziB/qmpS1mD6qyyFDpR23kUwu3TkgAbwMXBDoqK+pdwfaF9uo9XaLHNEH8lD5BZuG2BeDafm2o76DhNSo83MvcCPNXKLxu3BbX/FCMFO6O8RRqony4i91fEV1b8TbXrbJz1bwEYEnJRvmjnqI/389tQFeYvplXR2WdT9PCKyEAG+j8y6XgecIcdTqV/7gFfak1mp2S7mYHZDnXixsn3MjCP/cIxxJVDitKusnj1TdFqtSXl4tqGccbg/5Sqnt/EVSK4bGwwBxv/YmE0P9cbXLxuEVI0JYzgrQvC8TtUgd8kUu2jqi1/Yj9IWm3aFsl/hhh8YwYrv/gm8PV0TxkM= root@example1")
        .create();
    server
        .mock("GET", "/2021-01-03/meta-data/public-keys/1/openssh-key")
        .with_status(200)
        .with_body("ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABgQDj6FBVgkTt7/DB93VVLk6304Nx7WUjLBJDSCh38zjCimHUpeo9uYDxflfu2N1CLtrSImIKBVP/JRy9g7K4zmRAH/wXw2UxYziX+hZoFIpbW3GmYQqhjx2lDvIRXJI7blhHhTUNWX5f10lFAYOLqA9J859AB1w7ND09+MS3jQgSazCx17h+QZ0qQ6kLSfnXw9PMUOE1Xba9hD1nYj14ryTVj9jrFPMFuUfXdb/G9lsDJ+cGvdE2/RMuPfDmEdo04zvZ5fQJJKvS7OyAuYev4Y+JC8MhEr756ITDZ17yq4BEMo/8rNPxZ5Von/8xnvry+8/2C3ep9rZyHtCwpRb6WT6TndV2ddXKhEIneyd1XiOcWPJguHj5vSoMN3mo8k2PvznGauvxBstvpjUSFLQu869/ZQwyMnbQi3wnkJk5CpLXePXn1J9njocJjt8+SKGijmmIAsmYosx8gmmu3H1mvq9Wi0qqWDITMm+J24AZBEPBhwVrjhLZb5MKxylF6JFJJBs= root@example2")
        .create();

    let keys = provider.ssh_keys().unwrap();
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[0].comment, Some("root@example1".to_string()));
    assert_eq!(keys[1].comment, Some("root@example2".to_string()));
}

fn aws_get_maps() -> (
    BTreeMap<&'static str, &'static str>,
    HashMap<String, String>,
) {
    let instance_id = "test-instance-id";
    let instance_type = "test-instance-type";
    let ipv4_local = "test-ipv4-local";
    let ipv4_public = "test-ipv4-public";
    let ipv6 = "test-ipv6";
    let availability_zone = "test-availability-zone";
    let availability_zone_id = "test-availability-zone-id";
    let hostname = "test-hostname";
    let public_hostname = "test-public-hostname";
    let instance_id_doc = r#"{"region": "test-region"}"#;
    let region = "test-region";

    (
        BTreeMap::from([
            ("/2021-01-03/meta-data/instance-id", instance_id),
            ("/2021-01-03/meta-data/instance-type", instance_type),
            ("/2021-01-03/meta-data/local-ipv4", ipv4_local),
            ("/2021-01-03/meta-data/public-ipv4", ipv4_public),
            ("/2021-01-03/meta-data/ipv6", ipv6),
            (
                "/2021-01-03/meta-data/placement/availability-zone",
                availability_zone,
            ),
            (
                "/2021-01-03/meta-data/placement/availability-zone-id",
                availability_zone_id,
            ),
            ("/2021-01-03/meta-data/hostname", hostname),
            ("/2021-01-03/meta-data/public-hostname", public_hostname),
            (
                "/2021-01-03/dynamic/instance-identity/document",
                instance_id_doc,
            ),
        ]),
        HashMap::from([
            ("AWS_INSTANCE_ID".to_string(), instance_id.to_string()),
            ("AWS_INSTANCE_TYPE".to_string(), instance_type.to_string()),
            ("AWS_IPV4_LOCAL".to_string(), ipv4_local.to_string()),
            ("AWS_IPV4_PUBLIC".to_string(), ipv4_public.to_string()),
            ("AWS_IPV6".to_string(), ipv6.to_string()),
            (
                "AWS_AVAILABILITY_ZONE".to_string(),
                availability_zone.to_string(),
            ),
            (
                "AWS_AVAILABILITY_ZONE_ID".to_string(),
                availability_zone_id.to_string(),
            ),
            ("AWS_HOSTNAME".to_string(), hostname.to_string()),
            (
                "AWS_PUBLIC_HOSTNAME".to_string(),
                public_hostname.to_string(),
            ),
            ("AWS_REGION".to_string(), region.to_string()),
        ]),
    )
}

#[test]
fn test_aws_attributes() {
    let (endpoints, attributes) = aws_get_maps();

    let mut server = mockito::Server::new();
    for (endpoint, body) in endpoints {
        server
            .mock("GET", endpoint)
            .with_status(200)
            .with_body(body)
            .create();
    }

    let client = crate::retry::Client::try_new()
        .context("failed to create http client")
        .unwrap()
        .max_retries(0)
        .return_on_404(true)
        .mock_base_url(server.url());
    let provider = aws::AwsProvider { client };

    let v = provider.attributes().unwrap();
    assert_eq!(v, attributes);

    server.reset();
    provider.attributes().unwrap_err();
}

#[test]
fn test_aws_imds_version1() {
    let (endpoints, attributes) = aws_get_maps();

    let mut server = mockito::Server::new();
    let client = crate::retry::Client::try_new()
        .context("failed to create http client")
        .unwrap()
        .max_retries(0)
        .return_on_404(true)
        .mock_base_url(server.url());

    for (endpoint, body) in endpoints.clone() {
        server
            .mock("GET", endpoint)
            .with_status(200)
            .with_body(body)
            .create();
    }

    server
        .mock("PUT", "/latest/api/token")
        .match_header("X-aws-ec2-metadata-token-ttl-seconds", "21600")
        .with_status(403)
        .with_body("Forbidden")
        .create();

    let provider = aws::AwsProvider::with_client(client).unwrap();

    let v = provider.attributes().unwrap();
    assert_eq!(v, attributes);

    server.reset();
    provider.attributes().unwrap_err();
}

#[test]
fn test_aws_imds_version2() {
    let (endpoints, attributes) = aws_get_maps();

    let mut server = mockito::Server::new();
    let client = crate::retry::Client::try_new()
        .context("failed to create http client")
        .unwrap()
        .max_retries(0)
        .return_on_404(true)
        .mock_base_url(server.url());

    let token = "test-api-token";
    for (endpoint, body) in endpoints.clone() {
        server
            .mock("GET", endpoint)
            .match_header("X-aws-ec2-metadata-token", token)
            .with_status(200)
            .with_body(body)
            .create();
    }

    server
        .mock("PUT", "/latest/api/token")
        .match_header("X-aws-ec2-metadata-token-ttl-seconds", "21600")
        .with_status(200)
        .with_body(token)
        .create();

    let provider = aws::AwsProvider::with_client(client).unwrap();

    let v = provider.attributes().unwrap();
    assert_eq!(v, attributes);

    server.reset();
    provider.attributes().unwrap_err();
}
