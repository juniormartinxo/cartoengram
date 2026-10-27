#!/usr/bin/env python3
"""Call the project's It's a Plan REST API using local credentials."""

import argparse
import json
import os
from pathlib import Path
import sys
import urllib.error
import urllib.parse
import urllib.request


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


def settings():
    path = Path(__file__).resolve().parents[1] / '.itsaplan.local.json'
    config = json.loads(path.read_text()) if path.exists() else {}
    base = os.environ.get('ITSAPLAN_API_URL', config.get('api_url', 'http://localhost:43100'))
    parsed = urllib.parse.urlsplit(base)
    if (
        parsed.scheme not in ('http', 'https')
        or not parsed.netloc
        or parsed.username
        or parsed.password
        or parsed.query
        or parsed.fragment
    ):
        raise ValueError(
            'ITSAPLAN_API_URL must be an HTTP(S) API URL '
            'without credentials, query, or fragment'
        )
    key = os.environ.get('ITSAPLAN_API_KEY', '').strip()
    if not key:
        filename = os.environ.get('ITSAPLAN_API_KEY_FILE', config.get('api_key_file'))
        name = os.environ.get('ITSAPLAN_API_KEY_NAME', config.get('api_key_name', 'ITSAPLAN_AGENT_KEY'))
        if not filename:
            raise ValueError(
                'Configure ITSAPLAN_API_KEY or api_key_file in .itsaplan.local.json; '
                'see docs/agents/issue-tracker.md'
            )
        for line in Path(filename).expanduser().read_text().splitlines():
            field, separator, value = line.strip().partition('=')
            if separator and field.strip() == name:
                key = value.strip().strip('"').strip("'")
                break
        if not key:
            raise ValueError(f'Credential file has no nonempty {name} entry')
    return base.rstrip('/'), key


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('method', choices=('GET', 'POST', 'PATCH'))
    parser.add_argument('path', help='API path, e.g. /projects/jm.CRT')
    parser.add_argument('--body-file', type=Path, help='UTF-8 JSON payload file')
    args = parser.parse_args()
    if not args.path.startswith('/') or args.path.startswith('//') or '#' in args.path:
        parser.error('path must be an API path beginning with a single / and no fragment')
    if args.method == 'GET' and args.body_file:
        parser.error('GET does not accept --body-file')

    try:
        base, key = settings()
        payload = None
        if args.body_file:
            payload = json.dumps(
                json.loads(args.body_file.read_text(encoding='utf-8')),
                ensure_ascii=False,
            ).encode('utf-8')
    except (OSError, ValueError) as error:
        print(f'Configuration or payload error: {error}', file=sys.stderr)
        return 1

    request = urllib.request.Request(
        base + args.path, data=payload, method=args.method,
        headers={'x-api-key': key, 'Accept': 'application/json', 'Content-Type': 'application/json'},
    )
    try:
        with urllib.request.build_opener(NoRedirect).open(request, timeout=30) as response:
            body = response.read().decode('utf-8')
        if body:
            print(json.dumps(json.loads(body), ensure_ascii=False, indent=2))
        return 0
    except urllib.error.HTTPError as error:
        detail = error.read().decode('utf-8', errors='replace').replace(key, '[redacted]')
        print(f'HTTP {error.code}: {detail}', file=sys.stderr)
    except (urllib.error.URLError, OSError, ValueError) as error:
        print(f'API request failed: {str(error).replace(key, "[redacted]")}', file=sys.stderr)
    return 1


if __name__ == '__main__':
    sys.exit(main())
