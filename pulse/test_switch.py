import unittest
from types import SimpleNamespace
from unittest.mock import Mock, patch
import bridge


class SwitchTests(unittest.TestCase):
    def setUp(self):
        self.rows={i:{'type':'socks'} for i in (1,2)}
        self.settings={'pulse_port':10808}
        self.vpn=SimpleNamespace(reserved=lambda:False)
        self.current=self.session(1)
        self.target=self.session(2)
        self.restore=self.session(1)
        for hook in (patch.object(bridge,'rows',self.rows,create=True),
                     patch.object(bridge,'settings',self.settings,create=True),
                     patch.object(bridge.wg,'running',return_value={}),
                     patch.object(bridge.ctl,'blocked',return_value=False),
                     patch.object(bridge.advanced,'port_check'),
                     patch.object(bridge,'prepare_session',side_effect=lambda i,m:self.target if i==2 else self.restore),
                     patch.object(bridge,'verify_traffic'),
                     patch.object(bridge,'start_verified')):
            hook.start()
            self.addCleanup(hook.stop)

    def session(self,i):
        host=Mock()
        host.process.poll.return_value=0
        host.api.return_value={'profile':{'id':i}}
        return SimpleNamespace(host=host,mode='tun',i=i,port=10808,bindings={},attached='',isolated=False,
                               check_mode=Mock(return_value=True),close=Mock())

    def switch(self):
        return bridge.switch_profile(self.current,1,2,self.vpn)

    def test_stale_or_external(self):
        self.assertEqual(bridge.switch_profile(self.current,2,1,self.vpn)[1],'refused')
        bridge.wg.running.return_value={'peer':'test'}
        self.assertEqual(self.switch()[1],'refused')
        self.current.host.api.assert_not_called()
        self.current.close.assert_not_called()

    def test_profile_mismatch_must_not_report_success(self):
        self.assertEqual(self.switch()[1],'restored')
        self.assertEqual(self.current.i,1)

    def test_session_specific_rebuild(self):
        self.rows[2]['type']='wireguard'
        self.assertEqual(self.switch(),(self.target,'changed'))
        self.current.close.assert_called_once()
        bridge.advanced.port_check.assert_called_with(10808)

    def test_path_channel_and_failed_target(self):
        self.current.channel=object()
        bridge.start_verified.side_effect=[RuntimeError('offline'),None]
        self.assertEqual(self.switch(),(self.restore,'restored'))
        self.target.close.assert_called_once()

    def test_armed_blocks_rebuild(self):
        self.settings['kill_switch']='true'
        self.current.channel=object()
        self.assertEqual(self.switch()[1],'protected')
        self.current.close.assert_not_called()

    def test_armed_double_failure_keeps_controller(self):
        self.settings['kill_switch']='true'
        bridge.verify_traffic.side_effect=RuntimeError('unreachable')
        self.assertEqual(self.switch()[1],'unverified')
        self.assertTrue(self.current.switch_unverified)
        self.current.close.assert_not_called()

    def test_port_occupied_no_false_positive(self):
        self.rows[1]['type']='wireguard'
        bridge.advanced.port_check.side_effect=OSError()
        self.assertEqual(self.switch(),(None,'failed'))
        bridge.start_verified.assert_not_called()

    def test_no_overlap_if_old_process_survives(self):
        self.current.channel=object()
        self.current.host.process.poll.return_value=None
        self.assertEqual(self.switch()[1],'stopping')
        bridge.start_verified.assert_not_called()

    def test_verification_failure_on_both_paths(self):
        self.rows[1]['type']='wireguard'
        bridge.start_verified.side_effect=RuntimeError('offline')
        self.assertEqual(self.switch(),(None,'failed'))
        self.restore.close.assert_called_once()
        self.target.close.assert_called_once()
