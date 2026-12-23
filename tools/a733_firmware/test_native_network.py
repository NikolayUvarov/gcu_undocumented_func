"""A733 Live tests enable the agent without carrying another machine's identity."""
from pathlib import Path
import tempfile
import unittest

from package_native import bench_peer, link_conf, network_files, time_server, trial_modes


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

    def test_link_words_are_read_only_bring_up_steps(self):
        self.assertEqual(link_conf([]), b'baud=460800 dev\n')
        self.assertEqual(link_conf(['npu-identity']), b'baud=460800 dev npu-identity\n')
        for bad in (['mmc-write'], ['npu-identity', 'npu-identity'], ['uart'], ['aic8800']):
            with self.assertRaises(ValueError):
                link_conf(bad)

    def test_time_servers_are_timed_lines(self):
        files = network_files(time_servers=[time_server('89.109.251.19'), time_server('46.188.16.150')])
        self.assertEqual(files, {'netpolicy.txt': b'timed 89.109.251.19 udp 123 4294967295\ntimed 46.188.16.150 udp 123 4294967295\n'})
        for bad in ('192.168.2.1', '127.0.0.1', '224.0.0.1', '0.0.0.0', 'time.example'):
            with self.assertRaises(ValueError):
                time_server(bad)
        with self.assertRaises(ValueError):
            network_files(time_servers=['89.109.251.19'] * 2)

    def test_link_only_does_not_start_a_service_without_writable_state(self):
        self.assertEqual(trial_modes(True, None), b'link-console\n')
        with self.assertRaisesRegex(ValueError, '--effector-config'):
            trial_modes(False, None)
        self.assertEqual(trial_modes(False, Path('effector.conf')), b'maintenance\nlink-console\n')
        with self.assertRaisesRegex(ValueError, '--link-only'):
            trial_modes(True, Path('effector.conf'))

    def test_bench_refuses_wildcards_and_extra_lines(self):
        for endpoint in ('0.0.0.0:80', '127.0.0.1:443', '224.0.0.1:123', '255.255.255.255:99',
                         'example.test:80', '192.0.2.11', '192.0.2.11:0', '192.0.2.11:65536',
                         '192.0.2.11:80\nother dns', '192.0.2.11:+80'):
            with self.subTest(endpoint=endpoint), self.assertRaises(ValueError):
                bench_peer(endpoint)

    def test_only_pinned_endpoint_and_live_diagnostics(self):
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
            policy = b'effector-policy 1\nagent on\nlog ring\nlog boot\nscreen on\nreboot on\n'
            self.assertEqual(files['data/effector/policy'], policy)
            only_agent = network_files(config)
            self.assertEqual(only_agent['data/effector/policy'], policy)
            grant = b'effector 192.0.2.21 tcp 9443 31536000 10000000000'
            self.assertEqual(only_agent['netpolicy.txt'], grant + b'\n')
            self.assertNotIn('data/effector/agent_id', only_agent)
            self.assertEqual(files['netpolicy.txt'].splitlines(), [
                grant,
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
