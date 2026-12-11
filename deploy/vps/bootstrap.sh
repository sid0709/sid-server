#!/bin/bash
# One-time (and repeatable) setup of the VPS for sid-server, run as root from a copy of deploy/vps and deploy/core:
#
#   sudo bash bootstrap.sh "<deploy public key>"
#
# Makes the service user and the restricted deploy user, the systemd unit and the nginx site. It does not touch any
# other nginx site, and reloads nginx only when the whole configuration tests clean. Certificates: see docs/deploy-vps.md.
set -euo pipefail

pubkey=${1:?usage: bootstrap.sh "<deploy public key>"}
here=$(cd "$(dirname "$0")" && pwd)
site=browser.acornapply.com

# The service runs as `sid`: no login, no home.
id sid >/dev/null 2>&1 || useradd --system --user-group --no-create-home --shell /usr/sbin/nologin sid

# The deploy key logs in as `sid-deploy` and can only upload a binary (forced command) that root installs (sudoers).
id sid-deploy >/dev/null 2>&1 || useradd --create-home --shell /bin/bash --password '*' sid-deploy
install -d -o sid-deploy -g sid-deploy -m 0700 /home/sid-deploy/incoming /home/sid-deploy/.ssh
printf 'restrict,command="/usr/local/sbin/sid-deploy-receive" %s\n' "$pubkey" > /home/sid-deploy/.ssh/authorized_keys
chown sid-deploy:sid-deploy /home/sid-deploy/.ssh/authorized_keys
chmod 600 /home/sid-deploy/.ssh/authorized_keys

install -o root -g root -m 0755 "$here/sid-deploy-receive" /usr/local/sbin/sid-deploy-receive
install -o root -g root -m 0755 "$here/sid-deploy-install" /usr/local/sbin/sid-deploy-install
printf 'sid-deploy ALL=(root) NOPASSWD: /usr/local/sbin/sid-deploy-install\n' > /etc/sudoers.d/sid-deploy.tmp
chmod 440 /etc/sudoers.d/sid-deploy.tmp
visudo -cf /etc/sudoers.d/sid-deploy.tmp
mv -f /etc/sudoers.d/sid-deploy.tmp /etc/sudoers.d/sid-deploy

# systemd unit (the binary arrives with the first deploy, so only enable it here).
install -o root -g root -m 0644 "$here/../core/sid-server.service" /etc/systemd/system/sid-server.service
systemctl daemon-reload
systemctl enable sid-server

# nginx: add this one site, test everything, reload only on success.
install -o root -g root -m 0644 "$here/nginx-$site.conf" "/etc/nginx/sites-available/$site"
ln -sfn "/etc/nginx/sites-available/$site" "/etc/nginx/sites-enabled/$site"
if nginx -t; then
    systemctl reload nginx
else
    rm -f "/etc/nginx/sites-enabled/$site"
    echo "nginx -t failed; the new site was removed again and nginx was not reloaded" >&2
    exit 1
fi
echo "bootstrap done"
