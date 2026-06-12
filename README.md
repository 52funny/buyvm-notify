# BuyVM Notify

Polls the FranTech/BuyVM cart page every 5 seconds and sends an email when any
product has available quota.

## Configuration

Put SMTP settings in `.env`:

```dotenv
SMTP_HOST=smtp.example.com
SMTP_PORT=587
SMTP_USERNAME=your_user
SMTP_PASSWORD=your_password
SMTP_FROM=notify@example.com
NOTIFY_EMAIL=you@example.com
```

`SCHOLARONE_NOTIFY_EMAIL` is also supported as the recipient variable for the
existing `.env` file.

Optional settings:

```dotenv
BUYVM_URL=https://my.frantech.ca/cart.php?gid=37
POLL_INTERVAL_SECONDS=5
REQUEST_TIMEOUT_SECONDS=15
SMTP_USE_TLS=true
SMTP_USE_SSL=false
```

For port `465`, SSL is enabled automatically. For other ports, STARTTLS is
enabled by default.

## Usage

Run continuously:

```bash
cargo run --release
```

Run in the background:

```bash
./start.sh
tail -f buyvm_notify.log
```

Stop the background process:

```bash
./stop.sh
```

Check once without sending email:

```bash
cargo run --release -- --once --dry-run
```

Send a test email:

```bash
cargo run --release -- --test-email
```

Send a simulated stock notification:

```bash
cargo run --release -- --simulate-available
```

The program sends a notification only when a product first appears as available.
If that product later becomes unavailable, it can notify again on the next
available transition.
