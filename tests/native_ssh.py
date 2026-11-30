"""Run the actual TERM probe over an owned OpenSSH transport with temporary keys."""
import os
from pathlib import Path
import pwd
import shlex
import subprocess
import sys
import tempfile


def main(command):
    with tempfile.TemporaryDirectory(prefix='ptyra-ssh-') as folder:
        root = Path(folder)
        for key in ('host', 'client'):
            subprocess.run(['ssh-keygen', '-qt', 'ed25519', '-N', '', '-f', root / key],
                           check=True, timeout=15)
        config = root / 'sshd_config'
        config.write_text(f'HostKey {root}/host\nAuthorizedKeysFile {root}/client.pub\n'
                          'AuthenticationMethods publickey\nPasswordAuthentication no\n'
                          'KbdInteractiveAuthentication no\nUsePAM no\nPermitUserRC no\n'
                          'StrictModes no\nDisableForwarding yes\nPrintMotd no\n')
        known = root / 'known_hosts'
        known.write_text('ptyra-local ' + (root / 'host.pub').read_text())
        # Inetd mode connects ssh and sshd over private pipes. No listener,
        # system SSH config, SSH agent or pre-existing private key is involved.
        ssh = ['ssh', '-T', '-F', '/dev/null', '-o', 'BatchMode=yes', '-o', 'IdentityAgent=none',
               '-o', 'IdentitiesOnly=yes', '-o', 'StrictHostKeyChecking=yes',
               '-o', 'GlobalKnownHostsFile=/dev/null', '-o', f'UserKnownHostsFile={known}',
               '-o', 'ConnectTimeout=20', '-o', f'ProxyCommand=/usr/sbin/sshd -ie -f {config}',
               '-i', str(root / 'client'), '-l', pwd.getpwuid(os.geteuid()).pw_name, 'ptyra-local']
        subprocess.run(['tic', '-o', root / 'db', 'assets/ptyra.terminfo'], check=True)
        cmd = command.encode() + b'\n'
        prefix = b'\x1b]777;\x1ePTYRA-Q0000000000000000000000000000002a:'
        end = b'\x1f\x07'

        def run(shell, script):
            return subprocess.run(ssh + [shell], input=script, capture_output=True, timeout=30)

        remote = '/usr/bin/env HOME={} TERMINFO={} /bin/sh -s'.format(
            shlex.quote(folder), shlex.quote(str(root / 'db')))
        good = run(remote, cmd)
        assert good.returncode == 0 and good.stdout == prefix + b'YYYY' + end, good.stderr
        missing = run(remote, b'PATH=/nonexistent\n' + cmd)
        assert missing.returncode == 0 and missing.stdout == prefix + b'M' + end, missing.stderr
        # An old or reduced environment can provide infocmp without tput.
        tools = root / 'lookup'
        tools.mkdir()
        lookup = tools / 'infocmp'
        lookup.write_text('#!/bin/sh\nexit 1\n')
        lookup.chmod(0o700)
        reduced = run(remote, f'PATH={shlex.quote(str(tools))}\n'.encode() + cmd)
        assert reduced.returncode == 0 and reduced.stdout == prefix + b'UUUU' + end, reduced.stderr
        if Path('/usr/bin/fish').is_file():
            unsupported = run('/usr/bin/fish --no-config', cmd)
            assert prefix not in unsupported.stdout
        print('PASS: owned SSH session, real infocmp, missing tool and indeterminate lookup')


if __name__ == '__main__':
    main(sys.argv[1])
