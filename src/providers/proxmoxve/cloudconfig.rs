use crate::{
    network::{self, dracut_addr, DhcpSetting, NetworkRoute},
    providers::MetadataProvider,
    util::{deserialize_null_default, yaml_compat_options},
};
use anyhow::{Context, Result};
use ipnetwork::IpNetwork;
use openssh_keys::PublicKey;
use pnet_base::MacAddr;
use serde::Deserialize;
use slog_scope::warn;
use std::{
    collections::HashMap,
    fs::File,
    net::{AddrParseError, IpAddr},
    path::Path,
    str::FromStr,
};

#[derive(Debug)]
pub struct ProxmoxVECloudConfig {
    pub meta_data: ProxmoxVECloudMetaData,
    pub user_data: Option<ProxmoxVECloudUserData>,
    #[allow(dead_code)]
    pub vendor_data: ProxmoxVECloudVendorData,
    pub network_config: ProxmoxVECloudNetworkConfig,
}

#[derive(Debug, Deserialize)]
pub struct ProxmoxVECloudMetaData {
    #[serde(rename = "instance-id")]
    pub instance_id: String,
}

#[derive(Debug, Deserialize)]
pub struct ProxmoxVECloudUserData {
    pub hostname: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub ssh_authorized_keys: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct ProxmoxVECloudVendorData {}

#[derive(Debug, Deserialize)]
pub struct ProxmoxVECloudNetworkConfig {
    // Absent `config` must still fail; only coerce YAML null to an empty list.
    #[serde(deserialize_with = "deserialize_null_default")]
    pub config: Vec<ProxmoxVECloudNetworkConfigEntry>,
}

#[derive(Debug, Deserialize)]
pub struct ProxmoxVECloudNetworkConfigEntry {
    #[serde(rename = "type")]
    pub network_type: String,
    pub name: Option<String>,
    pub mac_address: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub address: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub subnets: Vec<ProxmoxVECloudNetworkConfigSubnet>,
}

#[derive(Debug, Deserialize)]
pub struct ProxmoxVECloudNetworkConfigSubnet {
    #[serde(rename = "type")]
    pub subnet_type: String,
    pub address: Option<String>,
    pub netmask: Option<String>,
    pub gateway: Option<String>,
}

impl ProxmoxVECloudConfig {
    pub fn try_new(path: &Path) -> Result<Self> {
        let mut user_data = None;
        let raw_user_data = std::fs::read_to_string(path.join("user-data"))
            .context("failed to read user-data file")?;

        if let Some(first_line) = raw_user_data.split('\n').next() {
            if first_line.starts_with("#cloud-config") {
                user_data =
                    serde_saphyr::from_str_with_options(&raw_user_data, yaml_compat_options())
                        .context("failed to parse user-data as YAML")?;
            }
        }

        if user_data.is_none() {
            warn!(
                "user-data does not have the expected header `#cloud-config`, ignoring this file"
            );
        }

        Ok(Self {
            user_data,
            meta_data: serde_saphyr::from_reader_with_options(
                File::open(path.join("meta-data")).context("failed to open meta-data file")?,
                yaml_compat_options(),
            )
            .context("failed to parse meta-data as YAML")?,
            vendor_data: serde_saphyr::from_reader_with_options(
                File::open(path.join("vendor-data")).context("failed to open vendor-data file")?,
                yaml_compat_options(),
            )
            .context("failed to parse vendor-data as YAML")?,
            network_config: serde_saphyr::from_reader_with_options(
                File::open(path.join("network-config"))
                    .context("failed to open network-config file")?,
                yaml_compat_options(),
            )
            .context("failed to parse network-config as YAML")?,
        })
    }
}

impl MetadataProvider for ProxmoxVECloudConfig {
    fn attributes(&self) -> Result<HashMap<String, String>> {
        let mut out = HashMap::new();

        out.insert(
            "PROXMOXVE_INSTANCE_ID".to_owned(),
            self.meta_data.instance_id.clone(),
        );

        if let Some(hostname) = self.hostname()? {
            out.insert("PROXMOXVE_HOSTNAME".to_owned(), hostname);
        }

        if let Some(first_interface) = self.networks()?.first() {
            first_interface.ip_addresses.iter().for_each(|ip| match ip {
                IpNetwork::V4(network) => {
                    out.insert("PROXMOXVE_IPV4".to_owned(), network.ip().to_string());
                }
                IpNetwork::V6(network) => {
                    out.insert("PROXMOXVE_IPV6".to_owned(), network.ip().to_string());
                }
            });
        }

        Ok(out)
    }

    fn hostname(&self) -> Result<Option<String>> {
        Ok(self
            .user_data
            .as_ref()
            .and_then(|user_data| user_data.hostname.clone())
            .filter(|hostname| !hostname.is_empty()))
    }

    fn ssh_keys(&self) -> Result<Vec<PublicKey>> {
        if let Some(user_data) = &self.user_data {
            return Ok(user_data
                .ssh_authorized_keys
                .iter()
                .map(|key| PublicKey::from_str(key))
                .collect::<Result<Vec<_>, _>>()?);
        }

        Ok(vec![])
    }

    fn networks(&self) -> Result<Vec<network::Interface>> {
        let nameservers = self
            .network_config
            .config
            .iter()
            .filter(|config| config.network_type == "nameserver")
            .collect::<Vec<_>>();

        if nameservers.len() > 1 {
            return Err(anyhow::anyhow!("too many nameservers, only one supported"));
        }

        let mut interfaces = self
            .network_config
            .config
            .iter()
            .filter(|config| config.network_type == "physical")
            .map(|entry| entry.to_interface())
            .collect::<Result<Vec<_>, _>>()?;

        for iface in interfaces.iter_mut() {
            if let Some(nameserver) = nameservers.first() {
                iface.nameservers = nameserver
                    .address
                    .iter()
                    .map(|ip| IpAddr::from_str(ip))
                    .collect::<Result<Vec<IpAddr>, AddrParseError>>()?;
            }
        }

        Ok(interfaces)
    }

    fn rd_network_kargs(&self) -> Result<Option<String>> {
        let mut kargs = Vec::new();
        let mut all_nameservers: Vec<IpAddr> = Vec::new();

        if let Ok(networks) = self.networks() {
            for iface in networks {
                // Add IP configuration if static
                for addr in iface.ip_addresses {
                    match addr {
                        IpNetwork::V4(network) => {
                            if let Some(gateway) = iface
                                .routes
                                .iter()
                                .find(|r| r.destination.is_ipv4() && r.destination.prefix() == 0)
                            {
                                kargs.push(format!(
                                    "ip={}::{}:{}:::off",
                                    network.ip(),
                                    gateway.gateway,
                                    network.mask()
                                ));
                            } else {
                                kargs.push(format!(
                                    "ip={}:::{}:::off",
                                    network.ip(),
                                    network.mask()
                                ));
                            }
                        }
                        IpNetwork::V6(network) => {
                            if let Some(gateway) = iface
                                .routes
                                .iter()
                                .find(|r| r.destination.is_ipv6() && r.destination.prefix() == 0)
                            {
                                kargs.push(format!(
                                    "ip={}::{}:{}:::off",
                                    dracut_addr(&IpAddr::V6(network.ip())),
                                    dracut_addr(&gateway.gateway),
                                    network.prefix()
                                ));
                            } else {
                                kargs.push(format!(
                                    "ip={}:::{}:::off",
                                    dracut_addr(&IpAddr::V6(network.ip())),
                                    network.prefix()
                                ));
                            }
                        }
                    }
                }

                // Add DHCP configuration
                if let Some(dhcp) = iface.dhcp {
                    match dhcp {
                        DhcpSetting::V4 => kargs.push("ip=dhcp".to_string()),
                        DhcpSetting::V6 => kargs.push("ip=dhcp6".to_string()),
                        DhcpSetting::Both => kargs.push("ip=any".to_string()),
                    }
                }

                // Collect nameservers from all interfaces. The same nameserver
                // list is attached to every interface, so deduplicate.
                for nameserver in &iface.nameservers {
                    if !all_nameservers.contains(nameserver) {
                        all_nameservers.push(*nameserver);
                    }
                }
            }
        }

        // dracut's `nameserver=` karg takes a single address and is repeated to
        // configure more than one; a comma-separated list is not valid there.
        for nameserver in &all_nameservers {
            kargs.push(format!("nameserver={}", dracut_addr(nameserver)));
        }

        if kargs.is_empty() {
            Ok(None)
        } else {
            Ok(Some(kargs.join(" ")))
        }
    }

    fn netplan_config(&self) -> Result<Option<String>> {
        // Convert network config to netplan format
        if let Ok(networks) = self.networks() {
            let mut ethernets = serde_json::Map::new();

            for iface in networks {
                let mut eth_config = serde_json::Map::new();

                // Add DHCP settings
                if let Some(dhcp) = iface.dhcp {
                    match dhcp {
                        DhcpSetting::V4 => {
                            eth_config.insert("dhcp4".into(), true.into());
                        }
                        DhcpSetting::V6 => {
                            eth_config.insert("dhcp6".into(), true.into());
                        }
                        DhcpSetting::Both => {
                            eth_config.insert("dhcp4".into(), true.into());
                            eth_config.insert("dhcp6".into(), true.into());
                        }
                    }
                }

                // Add static addresses if any
                if !iface.ip_addresses.is_empty() {
                    let addresses: Vec<String> = iface
                        .ip_addresses
                        .iter()
                        .map(|addr| addr.to_string())
                        .collect();
                    eth_config.insert("addresses".into(), addresses.into());
                }

                // Add nameservers if any
                if !iface.nameservers.is_empty() {
                    let nameservers: Vec<String> =
                        iface.nameservers.iter().map(|ns| ns.to_string()).collect();
                    eth_config.insert(
                        "nameservers".into(),
                        serde_json::json!({ "addresses": nameservers }),
                    );
                }

                if let Some(name) = iface.name {
                    ethernets.insert(name, eth_config.into());
                }
            }

            let netplan = serde_json::json!({
                "network": {
                    "ethernets": ethernets,
                }
            });

            Ok(Some(serde_saphyr::to_string(&netplan)?))
        } else {
            Ok(None)
        }
    }
}

impl ProxmoxVECloudNetworkConfigEntry {
    pub fn to_interface(&self) -> Result<network::Interface> {
        if self.network_type != "physical" {
            return Err(anyhow::anyhow!(
                "cannot convert config to interface: unsupported config type \"{}\"",
                self.network_type
            ));
        }

        let mut iface = network::Interface {
            name: self.name.clone(),

            // filled later
            nameservers: vec![],
            // filled below
            ip_addresses: vec![],
            // filled below
            routes: vec![],
            // filled below
            dhcp: None,
            // filled below because Option::try_map doesn't exist yet
            mac_address: None,

            // unsupported by proxmox ve
            bond: None,

            // default values
            path: None,
            priority: 20,
            unmanaged: false,
            required_for_online: None,
        };

        for subnet in &self.subnets {
            if subnet.subnet_type.contains("static") {
                if subnet.address.is_none() {
                    return Err(anyhow::anyhow!(
                        "cannot convert static subnet to interface: missing address"
                    ));
                }

                if let Some(netmask) = &subnet.netmask {
                    iface.ip_addresses.push(IpNetwork::with_netmask(
                        IpAddr::from_str(subnet.address.as_ref().unwrap())?,
                        IpAddr::from_str(netmask)?,
                    )?);
                } else {
                    iface
                        .ip_addresses
                        .push(IpNetwork::from_str(subnet.address.as_ref().unwrap())?);
                }

                if let Some(gateway) = &subnet.gateway {
                    let gateway = IpAddr::from_str(gateway)?;

                    let destination = if gateway.is_ipv6() {
                        IpNetwork::from_str("::/0")?
                    } else {
                        IpNetwork::from_str("0.0.0.0/0")?
                    };

                    iface.routes.push(NetworkRoute {
                        destination,
                        gateway,
                    });
                } else {
                    warn!("found subnet type \"static\" without gateway");
                }
            }

            if subnet.subnet_type == "dhcp" || subnet.subnet_type == "dhcp4" {
                iface.dhcp = iface
                    .dhcp
                    .map(|d| d.merge(DhcpSetting::V4))
                    .or(Some(DhcpSetting::V4))
            }
            if subnet.subnet_type == "dhcp6" {
                iface.dhcp = iface
                    .dhcp
                    .map(|d| d.merge(DhcpSetting::V6))
                    .or(Some(DhcpSetting::V6))
            }
            if subnet.subnet_type == "ipv6_slaac" {
                warn!("subnet type \"ipv6_slaac\" not supported, ignoring");
            }
        }

        if let Some(mac) = &self.mac_address {
            iface.mac_address = Some(MacAddr::from_str(mac)?);
        }

        Ok(iface)
    }
}
