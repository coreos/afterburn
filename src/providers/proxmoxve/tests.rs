use super::ProxmoxVECloudConfig;
use crate::{
    network::{self, DhcpSetting, NetworkRoute},
    providers::MetadataProvider,
};
use ipnetwork::IpNetwork;
use openssh_keys::PublicKey;
use pnet_base::MacAddr;
use std::{net::IpAddr, path::Path, str::FromStr};

#[test]
fn test_attributes() {
    let config = ProxmoxVECloudConfig::try_new(Path::new("tests/fixtures/proxmoxve/static"))
        .expect("cannot parse config");
    let attributes = config.attributes().expect("cannot get hostname");

    assert_eq!(attributes["PROXMOXVE_HOSTNAME"], "dummy".to_string());

    assert_eq!(
        attributes["PROXMOXVE_INSTANCE_ID"],
        "15a9919cb91024fbd1d70fa07f0efa749cbba03b".to_string()
    );

    assert_eq!(attributes["PROXMOXVE_IPV4"], "192.168.1.1".to_string());

    assert_eq!(
        attributes["PROXMOXVE_IPV6"],
        "2001:db8:85a3::8a2e:370:0".to_string()
    );
}

#[test]
fn test_hostname() {
    let config = ProxmoxVECloudConfig::try_new(Path::new("tests/fixtures/proxmoxve/dhcp"))
        .expect("cannot parse config");

    assert_eq!(
        config.hostname().expect("cannot get hostname"),
        Some("dummy".to_string())
    );
}

#[test]
fn test_ssh_keys() {
    let test_ssh_key = PublicKey::from_str("ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQDd1hElre4j44sbmULXyO5j6dRnkRFCMjEGtRSy2SuvFD8WyB5uectcEMvz7ORhQIVbPlz94wFjpSX5wl/gmSKL/7GOyerJo0Y2cvyjJJahuDn+JnIL0tT0HS1pJ5iJqQpxXeOAzMK5Heum+uGw9BzbiUHnRzjJr8Ltx4CAGMfubevD4SX32Q8BTQiaU4ZnGtdHo16pWwRsq1f6/UtL4gDCni9vm8QmmGDRloi/pBn1csjKw+volFyu/kSEmGLWow6NuT6TrhGAbMKas5HfYq0Mn3LGPZL7XjqJQ6CO0TzkG/BNplZT2tiwHtsvXsbePTp4ZUi4dkCMz2xR4eikaI1V dummy@dummy.local").unwrap();
    let config = ProxmoxVECloudConfig::try_new(Path::new("tests/fixtures/proxmoxve/dhcp"))
        .expect("cannot parse config");

    assert_eq!(
        config.ssh_keys().expect("cannot get ssh keys"),
        vec![test_ssh_key]
    );
}

#[test]
fn test_empty_ssh_authorized_keys() {
    // `ssh_authorized_keys:` (YAML null) must parse as an empty list, matching
    // historical serde_yaml behavior, instead of failing the whole cloud-config.
    use crate::util::yaml_compat_options;

    let user_data: super::ProxmoxVECloudUserData = serde_saphyr::from_str_with_options(
        "#cloud-config\nhostname: empty-keys\nssh_authorized_keys:\n",
        yaml_compat_options(),
    )
    .expect("null ssh_authorized_keys should deserialize");

    assert_eq!(user_data.hostname.as_deref(), Some("empty-keys"));
    assert!(user_data.ssh_authorized_keys.is_empty());
}

#[test]
fn test_null_network_address_and_subnets() {
    // Blank `address:` / `subnets:` are YAML null; accept them as empty lists.
    use crate::util::yaml_compat_options;

    let network: super::ProxmoxVECloudNetworkConfig = serde_saphyr::from_str_with_options(
        r#"
config:
  - type: physical
    name: eth0
    address:
    subnets:
      - type: dhcp
"#,
        yaml_compat_options(),
    )
    .expect("null address should deserialize");

    assert_eq!(network.config.len(), 1);
    assert!(network.config[0].address.is_empty());
    assert_eq!(network.config[0].subnets.len(), 1);
    assert_eq!(network.config[0].subnets[0].subnet_type, "dhcp");
}

#[test]
fn test_network_dhcp() {
    let config = ProxmoxVECloudConfig::try_new(Path::new("tests/fixtures/proxmoxve/dhcp"))
        .expect("cannot parse config");

    assert_eq!(
        config.networks().expect("cannot get networks"),
        vec![network::Interface {
            name: Some("eth0".to_owned()),
            mac_address: Some(MacAddr::from_str("01:23:45:67:89:00").unwrap()),
            path: None,
            priority: 20,
            dhcp: Some(DhcpSetting::V4),
            nameservers: vec![
                IpAddr::from_str("1.1.1.1").unwrap(),
                IpAddr::from_str("8.8.8.8").unwrap(),
                IpAddr::from_str("2001:4860:4860::8888").unwrap()
            ],
            ip_addresses: vec![],
            routes: vec![],
            bond: None,
            unmanaged: false,
            required_for_online: None
        }]
    );
}

#[test]
fn test_network_static() {
    let config = ProxmoxVECloudConfig::try_new(Path::new("tests/fixtures/proxmoxve/static"))
        .expect("cannot parse config");

    assert_eq!(
        config.networks().expect("cannot get networks"),
        vec![
            network::Interface {
                name: Some("eth0".to_owned()),
                mac_address: Some(MacAddr::from_str("01:23:45:67:89:00").unwrap()),
                path: None,
                priority: 20,
                nameservers: vec![
                    IpAddr::from_str("1.1.1.1").unwrap(),
                    IpAddr::from_str("8.8.8.8").unwrap()
                ],
                ip_addresses: vec![
                    IpNetwork::from_str("192.168.1.1/24").unwrap(),
                    IpNetwork::from_str("2001:0db8:85a3:0000:0000:8a2e:0370:0/24").unwrap(),
                ],
                dhcp: None,
                routes: vec![
                    NetworkRoute {
                        destination: IpNetwork::from_str("0.0.0.0/0").unwrap(),
                        gateway: IpAddr::from_str("192.168.1.254").unwrap(),
                    },
                    NetworkRoute {
                        destination: IpNetwork::from_str("::/0").unwrap(),
                        gateway: IpAddr::from_str("2001:0db8:85a3:0000:0000:8a2e:0370:9999")
                            .unwrap(),
                    },
                ],
                bond: None,
                unmanaged: false,
                required_for_online: None
            },
            network::Interface {
                name: Some("eth1".to_owned()),
                mac_address: Some(MacAddr::from_str("01:23:45:67:89:99").unwrap()),
                path: None,
                priority: 20,
                nameservers: vec![
                    IpAddr::from_str("1.1.1.1").unwrap(),
                    IpAddr::from_str("8.8.8.8").unwrap()
                ],
                ip_addresses: vec![
                    IpNetwork::from_str("192.168.42.1/24").unwrap(),
                    IpNetwork::from_str("2001:0db8:85a3:0000:0000:8a2e:4242:0/24").unwrap(),
                ],
                dhcp: None,
                routes: vec![
                    NetworkRoute {
                        destination: IpNetwork::from_str("0.0.0.0/0").unwrap(),
                        gateway: IpAddr::from_str("192.168.42.254").unwrap(),
                    },
                    NetworkRoute {
                        destination: IpNetwork::from_str("::/0").unwrap(),
                        gateway: IpAddr::from_str("2001:0db8:85a3:0000:0000:8a2e:4242:9999")
                            .unwrap(),
                    },
                ],
                bond: None,
                unmanaged: false,
                required_for_online: None
            },
        ]
    );
}

#[test]
fn test_invalid_user_data() {
    let config =
        ProxmoxVECloudConfig::try_new(Path::new("tests/fixtures/proxmoxve/invalid-user-data"))
            .expect("cannot parse config");

    assert!(config.hostname().unwrap().is_none());
    assert_eq!(config.ssh_keys().unwrap(), vec![]);
}

#[test]
fn test_network_kargs() {
    let config = ProxmoxVECloudConfig::try_new(Path::new("tests/fixtures/proxmoxve/static"))
        .expect("cannot parse config");

    let kargs = config.rd_network_kargs().expect("cannot get network kargs");
    assert!(kargs.is_some());
    let kargs = kargs.unwrap();

    // Check static IP configuration with gateway
    assert!(kargs.contains("ip=192.168.1.1::192.168.1.254:255.255.255.0:::off"));
    assert!(
        kargs.contains("ip=[2001:db8:85a3::8a2e:370:0]::[2001:db8:85a3::8a2e:370:9999]:24:::off")
    );

    // Check nameservers: one karg each, not a comma-separated list. This
    // fixture has two interfaces sharing one nameserver list, so each address
    // must still be emitted exactly once.
    assert!(!kargs.contains("nameserver=1.1.1.1,8.8.8.8"));
    assert_eq!(kargs.matches("nameserver=1.1.1.1").count(), 1);
    assert_eq!(kargs.matches("nameserver=8.8.8.8").count(), 1);
}

#[test]
fn test_network_kargs_dhcp() {
    let config = ProxmoxVECloudConfig::try_new(Path::new("tests/fixtures/proxmoxve/dhcp"))
        .expect("cannot parse config");

    let kargs = config.rd_network_kargs().expect("cannot get network kargs");
    assert!(kargs.is_some());
    let kargs = kargs.unwrap();

    // Check DHCP configuration
    assert!(kargs.contains("ip=dhcp"));

    // Check nameservers: one karg each, not a comma-separated list, with an
    // IPv6 address bracketed the way dracut expects.
    assert!(kargs.contains("nameserver=1.1.1.1"));
    assert!(kargs.contains("nameserver=8.8.8.8"));
    assert!(kargs.contains("nameserver=[2001:4860:4860::8888]"));
    assert!(!kargs.contains("nameserver=1.1.1.1,8.8.8.8"));
}

#[test]
fn test_network_kargs_no_gateway() {
    let config =
        ProxmoxVECloudConfig::try_new(Path::new("tests/fixtures/proxmoxve/static-no-gateway"))
            .expect("cannot parse config");

    let kargs = config.rd_network_kargs().expect("cannot get network kargs");
    assert!(kargs.is_some());
    let kargs = kargs.unwrap();

    // Check static IP configuration without gateway
    assert!(kargs.contains("ip=192.168.1.1:::255.255.255.0:::off"));

    // Check nameservers: one karg each, not a comma-separated list
    assert!(kargs.contains("nameserver=1.1.1.1"));
    assert!(kargs.contains("nameserver=8.8.8.8"));
    assert!(!kargs.contains("nameserver=1.1.1.1,8.8.8.8"));
}

#[test]
fn test_network_dhcp_dual() {
    let config = ProxmoxVECloudConfig::try_new(Path::new("tests/fixtures/proxmoxve/dhcp-dual"))
        .expect("cannot parse config");

    let networks = config.networks().expect("cannot get networks");
    let eth0 = networks
        .iter()
        .find(|i| i.name.as_deref() == Some("eth0"))
        .expect("eth0 not found");

    // dhcp4 and dhcp6 subnets on one interface merge into dual-stack.
    assert_eq!(eth0.dhcp, Some(DhcpSetting::Both));
}

#[test]
fn test_network_kargs_dhcp_dual() {
    let config = ProxmoxVECloudConfig::try_new(Path::new("tests/fixtures/proxmoxve/dhcp-dual"))
        .expect("cannot parse config");

    let kargs = config.rd_network_kargs().expect("cannot get network kargs");
    assert!(kargs.is_some());
    let kargs = kargs.unwrap();

    // Dual-stack DHCP maps to the "any" autoconf keyword.
    assert!(kargs.contains("ip=any"));

    // Check nameservers: one karg each, not a comma-separated list
    assert!(!kargs.contains("nameserver=1.1.1.1,8.8.8.8"));
    assert_eq!(kargs.matches("nameserver=1.1.1.1").count(), 1);
    assert_eq!(kargs.matches("nameserver=8.8.8.8").count(), 1);
}

#[test]
fn test_netplan_config_static() {
    let config = ProxmoxVECloudConfig::try_new(Path::new("tests/fixtures/proxmoxve/static"))
        .expect("cannot parse config");

    let netplan = config.netplan_config().expect("cannot get netplan config");
    assert!(netplan.is_some());
    let netplan = netplan.unwrap();

    // Parse the YAML to verify its structure
    let parsed: serde_json::Value = serde_saphyr::from_str(&netplan).expect("invalid YAML");

    // Check network configuration
    let network = &parsed["network"];
    assert!(network.is_object());

    // Check ethernet interfaces
    let ethernets = &network["ethernets"];
    assert!(ethernets.is_object());

    // Check eth0 configuration
    let eth0 = &ethernets["eth0"];
    assert!(eth0.is_object());

    // Verify static addresses
    let addresses = eth0["addresses"].as_array().unwrap();
    assert!(addresses.contains(&serde_json::Value::String("192.168.1.1/24".into())));
    assert!(addresses.contains(&serde_json::Value::String(
        "2001:db8:85a3::8a2e:370:0/24".into()
    )));

    // Verify nameservers
    let nameservers = &eth0["nameservers"]["addresses"];
    assert!(nameservers
        .as_array()
        .unwrap()
        .contains(&serde_json::Value::String("1.1.1.1".into())));
    assert!(nameservers
        .as_array()
        .unwrap()
        .contains(&serde_json::Value::String("8.8.8.8".into())));

    let eth1 = &ethernets["eth1"];
    assert!(eth1.is_object());

    let nameservers = &eth1["nameservers"]["addresses"];
    assert!(nameservers
        .as_array()
        .unwrap()
        .contains(&serde_json::Value::String("1.1.1.1".into())));
    assert!(nameservers
        .as_array()
        .unwrap()
        .contains(&serde_json::Value::String("8.8.8.8".into())));
}

#[test]
fn test_netplan_config_dhcp() {
    let config = ProxmoxVECloudConfig::try_new(Path::new("tests/fixtures/proxmoxve/dhcp"))
        .expect("cannot parse config");

    let netplan = config.netplan_config().expect("cannot get netplan config");
    assert!(netplan.is_some());
    let netplan = netplan.unwrap();

    // Parse the YAML to verify its structure
    let parsed: serde_json::Value = serde_saphyr::from_str(&netplan).expect("invalid YAML");

    // Check network configuration
    let network = &parsed["network"];
    let ethernets = &network["ethernets"];
    let eth0 = &ethernets["eth0"];

    // Verify DHCP configuration
    assert_eq!(eth0["dhcp4"], serde_json::Value::Bool(true));

    // Verify nameservers
    let nameservers = &eth0["nameservers"]["addresses"];
    assert!(nameservers
        .as_array()
        .unwrap()
        .contains(&serde_json::Value::String("1.1.1.1".into())));
    assert!(nameservers
        .as_array()
        .unwrap()
        .contains(&serde_json::Value::String("8.8.8.8".into())));
}

#[test]
fn test_netplan_config_dhcp_dual() {
    let config = ProxmoxVECloudConfig::try_new(Path::new("tests/fixtures/proxmoxve/dhcp-dual"))
        .expect("cannot parse config");

    let netplan = config.netplan_config().expect("cannot get netplan config");
    assert!(netplan.is_some());
    let netplan = netplan.unwrap();

    let parsed: serde_json::Value = serde_saphyr::from_str(&netplan).expect("invalid YAML");
    let eth0 = &parsed["network"]["ethernets"]["eth0"];

    // Dual-stack DHCP enables both families in netplan.
    assert_eq!(eth0["dhcp4"], serde_json::Value::Bool(true));
    assert_eq!(eth0["dhcp6"], serde_json::Value::Bool(true));
}

#[test]
fn test_no_hostname() {
    let test_ssh_key = PublicKey::from_str("ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQDd1hElre4j44sbmULXyO5j6dRnkRFCMjEGtRSy2SuvFD8WyB5uectcEMvz7ORhQIVbPlz94wFjpSX5wl/gmSKL/7GOyerJo0Y2cvyjJJahuDn+JnIL0tT0HS1pJ5iJqQpxXeOAzMK5Heum+uGw9BzbiUHnRzjJr8Ltx4CAGMfubevD4SX32Q8BTQiaU4ZnGtdHo16pWwRsq1f6/UtL4gDCni9vm8QmmGDRloi/pBn1csjKw+volFyu/kSEmGLWow6NuT6TrhGAbMKas5HfYq0Mn3LGPZL7XjqJQ6CO0TzkG/BNplZT2tiwHtsvXsbePTp4ZUi4dkCMz2xR4eikaI1V dummy@dummy.local").unwrap();
    let config = ProxmoxVECloudConfig::try_new(Path::new("tests/fixtures/proxmoxve/no-hostname"))
        .expect("cannot parse config");

    assert!(config.hostname().unwrap().is_none());
    assert!(!config
        .attributes()
        .unwrap()
        .contains_key("PROXMOXVE_HOSTNAME"));
    assert_eq!(config.ssh_keys().unwrap(), vec![test_ssh_key]);
}

#[test]
fn test_empty_hostname() {
    let config =
        ProxmoxVECloudConfig::try_new(Path::new("tests/fixtures/proxmoxve/empty-hostname"))
            .expect("cannot parse config");

    assert!(config.hostname().unwrap().is_none());
    assert!(!config
        .attributes()
        .unwrap()
        .contains_key("PROXMOXVE_HOSTNAME"));
}
