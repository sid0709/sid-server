#!/bin/bash
# Setup of the VPS for sid-server and its landing page, run as root from a copy of deploy/vps and deploy/core. Safe to
# run again: it keeps the deploy key unless given a new one and never overwrites an nginx site that certbot has edited.
#
#   sudo bash bootstrap.sh "<deploy public key>"     first run
#   sudo bash bootstrap.sh                           later runs: refresh the scripts, the unit and the nginx routes
#
# Makes the service user and the restricted deploy user, the systemd unit, the web root and the nginx site. It does not
# touch any other nginx site, and reloads nginx only when the whole configuration tests clean (otherwise it puts this
# site's files back as they were). Certificates: see docs/deploy-vps.md.
set -euo pipefail

pubkey=${1:-}
here=$(cd "$(dirname "$0")" && pwd)
site=helpmesid.com
web_root=/var/www/$site
authorized_keys=/home/sid-deploy/.ssh/authorized_keys

# The service runs as `sid`: no login, no home. The crash-report service runs as `sid-crash`, apart from the accounts.
id sid >/dev/null 2>&1 || useradd --system --user-group --no-create-home --shell /usr/sbin/nologin sid
id sid-crash >/dev/null 2>&1 || useradd --system --user-group --no-create-home --shell /usr/sbin/nologin sid-crash

# The deploy key logs in as `sid-deploy` and can only upload a binary or the built page (forced command). The binary is
# installed by root (sudoers); the page needs no root: sid-deploy owns the web root.
id sid-deploy >/dev/null 2>&1 || useradd --create-home --shell /bin/bash --password '*' sid-deploy
install -d -o sid-deploy -g sid-deploy -m 0700 /home/sid-deploy/incoming /home/sid-deploy/.ssh
if [ -n "$pubkey" ]; then
    printf 'restrict,command="/usr/local/sbin/sid-deploy-receive" %s\n' "$pubkey" > "$authorized_keys"
elif [ ! -s "$authorized_keys" ]; then
    echo "no deploy key is installed yet: run again with the public key as the argument" >&2
    exit 1
fi
chown sid-deploy:sid-deploy "$authorized_keys"
chmod 600 "$authorized_keys"

install -d -o sid-deploy -g sid-deploy -m 0755 "$web_root" "$web_root/releases"
# The Mac app is served from here (nginx: /downloads/). It is not in releases/, which every site deploy replaces. It
# belongs to the administrator who runs this, who uploads each new release with scp, without root.
install -d -o "${SUDO_USER:-root}" -g "$(id -gn "${SUDO_USER:-root}")" -m 0755 "$web_root/downloads"

install -o root -g root -m 0755 "$here/sid-deploy-receive" /usr/local/sbin/sid-deploy-receive
install -o root -g root -m 0755 "$here/sid-deploy-install" /usr/local/sbin/sid-deploy-install
printf 'sid-deploy ALL=(root) NOPASSWD: /usr/local/sbin/sid-deploy-install\n' > /etc/sudoers.d/sid-deploy.tmp
chmod 440 /etc/sudoers.d/sid-deploy.tmp
visudo -cf /etc/sudoers.d/sid-deploy.tmp
mv -f /etc/sudoers.d/sid-deploy.tmp /etc/sudoers.d/sid-deploy

# systemd unit (the binary arrives with the first deploy, so only enable it here).
install -o root -g root -m 0644 "$here/../core/sid-server.service" /etc/systemd/system/sid-server.service
install -o root -g root -m 0644 "$here/sid-crash.service" /etc/systemd/system/sid-crash.service
systemctl daemon-reload
systemctl enable sid-server sid-crash

# nginx: only this site's two files are touched. The routes live in one snippet that is always refreshed. The site file
# is created only when it is missing (certbot has edited it since); an older one that proxied every path to the
# service is switched to the snippet once. Nothing is reloaded unless the whole configuration tests clean.
available=/etc/nginx/sites-available/$site
enabled=/etc/nginx/sites-enabled/$site
snippet=/etc/nginx/snippets/sid-browser.conf
backups=/var/backups/sid-bootstrap
keep=$backups/$(date -u +%Y%m%d%H%M%S)
install -d -m 0755 /etc/nginx/snippets
install -d -m 0700 "$backups" "$keep"

had_site=0
had_snippet=0
if [ -e "$available" ]; then cp -a "$available" "$keep/site"; had_site=1; fi
if [ -e "$snippet" ]; then cp -a "$snippet" "$keep/snippet"; had_snippet=1; fi

put_back() {
    if [ "$had_site" = 1 ]; then cp -a "$keep/site" "$available"; else rm -f "$available" "$enabled"; fi
    if [ "$had_snippet" = 1 ]; then cp -a "$keep/snippet" "$snippet"; else rm -f "$snippet"; fi
}

# The old site had one `location /` block that proxied everything; the snippet takes its place.
switch_site_to_snippet() {
    grep -q 'snippets/sid-browser.conf' "$available" && return 0
    local blocks
    blocks=$(grep -cE '^[[:space:]]*location[[:space:]]+/[[:space:]]*\{' "$available" || true)
    if [ "$blocks" != 1 ]; then
        echo "found $blocks 'location /' blocks in $available; replace the proxy block by hand with: include snippets/sid-browser.conf;" >&2
        return 1
    fi
    perl -0pi -e 's|^[ \t]*location[ \t]+/[ \t]*\{[^{}]*\}[ \t]*\n|    include snippets/sid-browser.conf;\n|m' "$available"
}

install -o root -g root -m 0644 "$here/nginx-browser-routes.conf" "$snippet"
if [ "$had_site" = 0 ]; then
    install -o root -g root -m 0644 "$here/nginx-$site.conf" "$available"
elif ! switch_site_to_snippet; then
    put_back
    exit 1
fi
ln -sfn "$available" "$enabled"

if nginx -t; then
    systemctl reload nginx
else
    put_back
    echo "nginx -t failed: this site's nginx files were put back as they were and nginx was not reloaded" >&2
    exit 1
fi

# Keep the ten newest copies of what was there before.
printf '%s\n' "$backups"/* | sort | head -n -10 | xargs -r rm -rf --
echo "bootstrap done"
