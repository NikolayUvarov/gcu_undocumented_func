"""A733 Live networking is opt-in and carries no identity from another machine."""
from pathlib import Path
import tempfile
import unittest

from package_native import bench_peer, link_conf, network_files, trial_modes


class LiveNetwork(unittest.TestCase):
    def test_link_words_are_opt_in_bring_up_steps(self):
        self.assertEqual(link_conf([]), b'baud=460800 dev\n')
        self.assertEqual(link_conf(['npu-identity']), b'baud=460800 dev npu-identity\n')
        self.assertEqual(link_conf(['npu-job']), b'baud=460800 dev npu-job\n')
        for bad in (['mmc-write'], ['npu-identity', 'npu-identity'], ['uart']):
            with self.assertRaises(ValueError):
                link_conf(bad)

    source = ('# owner comment\neffector-config 1\nserver https://example.test:9443/effector/\n'
              'pin leaf:' + '15' * 32 + '\npin spki:' + 'a7' * 32 + '\naddress 192.0.2.21\n'
              'hostname source-machine\ntoken none\nrestart-after 123\n')

    def test_bench_only(self):
        self.assertEqual(network_files(), {})
        self.assertEqual(network_files(bench=bench_peer('192.0.2.33:49152')), {
            'netpolicy.txt': b'netbench 192.0.2.33 tcp 49152 3600 67108864\n'
                             b'netbench 192.0.2.33 udp 49152 3600 67108864\n'})

    def test_link_only_does_not_start_a_service_without_writable_state(self):
        self.assertEqual(trial_modes(True, None), b'link-console\n')
        self.assertEqual(trial_modes(False, None), b'maintenance\nlink-console\nremote-update\n')
        with self.assertRaisesRegex(ValueError, '--link-only'):
            trial_modes(True, Path('effector.conf'))

    def test_bench_refuses_wildcards_and_extra_lines(self):
        for endpoint in ('0.0.0.0:80', '127.0.0.1:443', '224.0.0.1:123', '255.255.255.255:99',
                         'example.test:80', '192.0.2.11', '192.0.2.11:0', '192.0.2.11:65536',
                         '192.0.2.11:80\nother dns', '192.0.2.11:+80'):
            with self.subTest(endpoint=endpoint), self.assertRaises(ValueError):
                bench_peer(endpoint)

    def test_only_pinned_endpoint_and_denied_actions(self):
        with tempfile.TemporaryDirectory() as tmp:
            d = Path(tmp)
            for name in ('token', 'agent_id', 'policy', 'journal', 'netpolicy.txt'):
                (d / name).write_text('unrelated')
            config = d / 'effector.conf'
            config.write_bytes(self.source.replace('\n', '\r\n').encode())
            files = network_files(config, bench_peer('192.0.2.43:4321'))
            self.assertEqual(set(files), {'data/effector/effector.conf', 'data/effector/policy', 'netpolicy.txt'})
            saved = files['data/effector/effector.conf'].decode()
            self.assertNotIn('owner comment', saved)
            self.assertNotIn('source-machine', saved)
            self.assertIn('hostname mind-a733-live\n', saved)
            self.assertIn('restart-after 123\n', saved)
            self.assertIn('pin leaf:' + '15' * 32, saved)
            self.assertIn('pin spki:' + 'a7' * 32, saved)
            self.assertIn('server https://example.test:9443/effector/\n', saved)
            self.assertEqual(files['data/effector/policy'], b'effector-policy 1\nagent off\n')
            self.assertEqual(files['netpolicy.txt'].splitlines(), [
                b'effector 192.0.2.21 tcp 9443 3600 67108864',
                b'netbench 192.0.2.43 tcp 4321 3600 67108864',
                b'netbench 192.0.2.43 udp 4321 3600 67108864'])

    def test_credentials_and_malformed_input_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            config = Path(tmp) / 'effector.conf'
            for candidate in (self.source.replace('token none', ''), self.source.replace('token none', 'token private'),
                              self.source.replace('192.0.2.21', '0.0.0.0'), self.source.replace('https:', 'http:'),
                              self.source.replace('pin leaf:', 'pin leaf:00'), self.source + 'agent_id other\n',
                              self.source + '#' * 2048):
                config.write_text(candidate)
                with self.assertRaises(ValueError):
                    network_files(config)


if __name__ == '__main__':
    unittest.main()
