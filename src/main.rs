use anyhow::{anyhow, Context, Result};
use lettre::message::Mailbox;
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{Message, SmtpTransport, Transport};
use reqwest::blocking::Client;
use scraper::{Html, Selector};
use std::collections::HashSet;
use std::env;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;
use url::Url;

const DEFAULT_URL: &str = "https://my.frantech.ca/cart.php?gid=37";
const DEFAULT_INTERVAL_SECONDS: u64 = 5;
const USER_AGENT: &str = concat!(
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) ",
    "AppleWebKit/537.36 (KHTML, like Gecko) Chrome/125 Safari/537.36"
);

#[derive(Debug, Clone)]
struct Config {
    url: String,
    interval: Duration,
    timeout: Duration,
    once: bool,
    dry_run: bool,
    test_email: bool,
    simulate_available: bool,
}

#[derive(Debug, Clone)]
struct Product {
    name: String,
    link: String,
    quantity: u32,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("ERROR: {error:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let env_file = find_env_file_arg();
    load_env(&env_file)?;
    let config = parse_args(env_file)?;

    if config.test_email {
        send_test_email()?;
        println!("Sent test email.");
        return Ok(());
    }

    if config.simulate_available {
        send_simulated_available_email(&config.url)?;
        println!("Sent simulated availability email.");
        return Ok(());
    }

    let client = Client::builder()
        .user_agent(USER_AGENT)
        .timeout(config.timeout)
        .build()
        .context("failed to create HTTP client")?;

    let mut notified_links = HashSet::new();

    loop {
        match check_available_products(&client, &config.url) {
            Ok(available_products) => {
                let current_links = available_products
                    .iter()
                    .map(|product| product.link.clone())
                    .collect::<HashSet<_>>();
                let new_products = available_products
                    .iter()
                    .filter(|product| !notified_links.contains(&product.link))
                    .cloned()
                    .collect::<Vec<_>>();

                if new_products.is_empty() {
                    println!(
                        "No new available products. Currently available: {}.",
                        available_products.len()
                    );
                } else {
                    let (subject, body) = format_notification(&new_products, &config.url);
                    if config.dry_run {
                        println!("DRY RUN: {subject}\n{body}\n");
                    } else {
                        send_email(&subject, &body).context("failed to send SMTP notification")?;
                        println!("Sent notification for {} product(s).", new_products.len());
                    }
                }

                notified_links.retain(|link| current_links.contains(link));
                notified_links.extend(current_links);
            }
            Err(error) => {
                eprintln!("ERROR: {error:#}");
            }
        }

        if config.once {
            break;
        }

        thread::sleep(config.interval);
    }

    Ok(())
}

fn find_env_file_arg() -> PathBuf {
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--env-file" {
            if let Some(value) = args.next() {
                return PathBuf::from(value);
            }
        } else if let Some(value) = arg.strip_prefix("--env-file=") {
            return PathBuf::from(value);
        }
    }
    PathBuf::from(".env")
}

fn load_env(path: &PathBuf) -> Result<()> {
    if path.exists() {
        dotenvy::from_path(path)
            .with_context(|| format!("failed to load env file {}", path.display()))?;
    }
    Ok(())
}

fn parse_args(env_file: PathBuf) -> Result<Config> {
    let mut url = env::var("BUYVM_URL").unwrap_or_else(|_| DEFAULT_URL.to_string());
    let mut interval =
        Duration::from_secs(env_u64("POLL_INTERVAL_SECONDS", DEFAULT_INTERVAL_SECONDS)?);
    let mut timeout = Duration::from_secs(env_u64("REQUEST_TIMEOUT_SECONDS", 15)?);
    let mut once = false;
    let mut dry_run = false;
    let mut test_email = false;
    let mut simulate_available = false;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--url" => url = next_arg(&mut args, "--url")?,
            "--interval" => {
                interval = Duration::from_secs(next_arg(&mut args, "--interval")?.parse()?)
            }
            "--timeout" => {
                timeout = Duration::from_secs(next_arg(&mut args, "--timeout")?.parse()?)
            }
            "--env-file" => {
                let _ = next_arg(&mut args, "--env-file")?;
            }
            "--once" => once = true,
            "--dry-run" => dry_run = true,
            "--test-email" => test_email = true,
            "--simulate-available" => simulate_available = true,
            "--help" | "-h" => {
                print_help();
                std::process::exit(0);
            }
            _ if arg.starts_with("--url=") => {
                url = arg.trim_start_matches("--url=").to_string();
            }
            _ if arg.starts_with("--interval=") => {
                interval = Duration::from_secs(arg.trim_start_matches("--interval=").parse()?);
            }
            _ if arg.starts_with("--timeout=") => {
                timeout = Duration::from_secs(arg.trim_start_matches("--timeout=").parse()?);
            }
            _ if arg.starts_with("--env-file=") => {}
            _ => return Err(anyhow!("unknown argument: {arg}")),
        }
    }

    let _ = env_file;

    Ok(Config {
        url,
        interval,
        timeout,
        once,
        dry_run,
        test_email,
        simulate_available,
    })
}

fn next_arg(args: &mut impl Iterator<Item = String>, name: &str) -> Result<String> {
    args.next()
        .ok_or_else(|| anyhow!("missing value for argument {name}"))
}

fn env_u64(name: &str, default: u64) -> Result<u64> {
    match env::var(name) {
        Ok(value) => value
            .parse()
            .with_context(|| format!("{name} must be a positive integer")),
        Err(_) => Ok(default),
    }
}

fn print_help() {
    println!(
        "\
Usage: buyvm-notify [options]

Options:
  --url <url>          Page to poll. Defaults to BUYVM_URL or {DEFAULT_URL}
  --interval <secs>   Polling interval. Defaults to POLL_INTERVAL_SECONDS or 5
  --timeout <secs>    Request timeout. Defaults to REQUEST_TIMEOUT_SECONDS or 15
  --env-file <path>   Env file path. Defaults to .env
  --once              Check once and exit
  --dry-run           Print notification instead of sending email
  --test-email        Send a test email and exit
  --simulate-available Send a fake stock notification and exit
  -h, --help          Show this help
"
    );
}

fn check_available_products(client: &Client, url: &str) -> Result<Vec<Product>> {
    let html = client
        .get(url)
        .send()
        .with_context(|| format!("failed to fetch {url}"))?
        .error_for_status()
        .with_context(|| format!("server returned an error for {url}"))?
        .text()
        .context("failed to read response body")?;

    Ok(parse_products(&html, url)?
        .into_iter()
        .filter(|product| product.quantity > 0)
        .collect())
}

fn parse_products(page_html: &str, base_url: &str) -> Result<Vec<Product>> {
    let document = Html::parse_document(page_html);
    let package_selector = selector(".package")?;
    let name_selector = selector(".package-name")?;
    let qty_selector = selector(".package-qty")?;
    let button_selector = selector("a.btn-primary[href*=\"cart.php\"][href*=\"a=add\"]")?;
    let base = Url::parse(base_url).with_context(|| format!("invalid base URL: {base_url}"))?;

    let mut products = Vec::new();

    for package in document.select(&package_selector) {
        let Some(name_node) = package.select(&name_selector).next() else {
            continue;
        };
        let Some(button_node) = package.select(&button_selector).next() else {
            continue;
        };

        let name = normalize_space(&name_node.text().collect::<Vec<_>>().join(" "));
        let href = button_node.value().attr("href").unwrap_or("").trim();
        if name.is_empty() || href.is_empty() {
            continue;
        }

        let quantity_text = package
            .select(&qty_selector)
            .next()
            .map(|node| normalize_space(&node.text().collect::<Vec<_>>().join(" ")))
            .unwrap_or_default();
        let quantity = parse_quantity(&quantity_text);
        let link = base
            .join(href)
            .with_context(|| format!("invalid product link: {href}"))?
            .to_string();

        products.push(Product {
            name,
            link,
            quantity,
        });
    }

    Ok(products)
}

fn selector(input: &str) -> Result<Selector> {
    Selector::parse(input).map_err(|_| anyhow!("invalid CSS selector: {input}"))
}

fn normalize_space(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parse_quantity(value: &str) -> u32 {
    let lower = value.to_ascii_lowercase();
    let Some(available_index) = lower.find("available") else {
        return 0;
    };

    lower[..available_index]
        .split(|character: char| !character.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .last()
        .and_then(|part| part.parse().ok())
        .unwrap_or(0)
}

fn format_notification(products: &[Product], source_url: &str) -> (String, String) {
    let names = products
        .iter()
        .map(|product| product.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let subject = format!("BuyVM 有库存: {names}");
    let mut body = String::from("检测到以下 BuyVM 产品有可用额度：\n\n");

    for product in products {
        body.push_str(&format!(
            "产品: {}\n额度: {} Available\n链接: {}\n\n",
            product.name, product.quantity, product.link
        ));
    }

    body.push_str(&format!("监控页面: {source_url}"));
    (subject, body)
}

fn send_email(subject: &str, body: &str) -> Result<()> {
    let host = require_env("SMTP_HOST")?;
    let port = env_u16("SMTP_PORT", 587)?;
    let username = env::var("SMTP_USERNAME").unwrap_or_default();
    let password = env::var("SMTP_PASSWORD").unwrap_or_default();
    let sender = require_env("SMTP_FROM")?;
    let recipient = env::var("NOTIFY_EMAIL")
        .or_else(|_| env::var("SCHOLARONE_NOTIFY_EMAIL"))
        .context("missing recipient: set NOTIFY_EMAIL or SCHOLARONE_NOTIFY_EMAIL")?;
    let use_ssl = env_bool("SMTP_USE_SSL", port == 465);
    let use_tls = env_bool("SMTP_USE_TLS", !use_ssl);

    let email = Message::builder()
        .from(sender.parse::<Mailbox>()?)
        .to(recipient.parse::<Mailbox>()?)
        .subject(subject)
        .body(body.to_string())?;

    let tls_parameters = TlsParameters::new(host.clone())?;
    let tls = if use_ssl {
        Tls::Wrapper(tls_parameters)
    } else if use_tls {
        Tls::Required(tls_parameters)
    } else {
        Tls::None
    };

    let mut builder = SmtpTransport::builder_dangerous(&host)
        .port(port)
        .tls(tls)
        .timeout(Some(Duration::from_secs(30)));

    if !username.is_empty() || !password.is_empty() {
        builder = builder.credentials(Credentials::new(username, password));
    }

    builder.build().send(&email)?;
    Ok(())
}

fn send_test_email() -> Result<()> {
    send_email(
        "BuyVM Notify 测试邮件",
        "这是一封 BuyVM Notify 测试邮件。\n\n如果你收到这封邮件，说明 .env 中的 SMTP 配置可以正常发送通知。",
    )
    .context("failed to send test email")
}

fn send_simulated_available_email(source_url: &str) -> Result<()> {
    let products = vec![Product {
        name: "LV RYZEN KVM 1GB".to_string(),
        link: "https://my.frantech.ca/cart.php?a=add&pid=1411".to_string(),
        quantity: 1,
    }];
    let (subject, body) = format_notification(&products, source_url);
    send_email(&subject, &body).context("failed to send simulated availability email")
}

fn require_env(name: &str) -> Result<String> {
    env::var(name).with_context(|| format!("missing environment variable: {name}"))
}

fn env_u16(name: &str, default: u16) -> Result<u16> {
    match env::var(name) {
        Ok(value) => value
            .parse()
            .with_context(|| format!("{name} must be a valid port")),
        Err(_) => Ok(default),
    }
}

fn env_bool(name: &str, default: bool) -> bool {
    match env::var(name) {
        Ok(value) => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        ),
        Err(_) => default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_available_products() {
        let html = r#"
        <div class="package" id="product2">
            <h3 class="package-name">LV RYZEN KVM 1GB</h3>
            <div class="package-footer">
                <a href="cart.php?a=add&amp;pid=1411" class="btn btn-lg btn-primary" id="product2-order-button">
                    Order Now
                </a>
                <div class="package-qty">2 Available</div>
            </div>
        </div>
        "#;

        let products = parse_products(html, DEFAULT_URL).unwrap();

        assert_eq!(products.len(), 1);
        assert_eq!(products[0].name, "LV RYZEN KVM 1GB");
        assert_eq!(
            products[0].link,
            "https://my.frantech.ca/cart.php?a=add&pid=1411"
        );
        assert_eq!(products[0].quantity, 2);
    }

    #[test]
    fn missing_quantity_is_zero() {
        assert_eq!(parse_quantity("0 Available"), 0);
        assert_eq!(parse_quantity("12 Available"), 12);
        assert_eq!(parse_quantity("Sold Out"), 0);
    }
}
