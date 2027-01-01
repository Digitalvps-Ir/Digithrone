import unittest
from unittest.mock import Mock
import winvpn


class Recovery(unittest.TestCase):
    def setUp(self):
        self.now=0
        self.nic='a'
        self.busy=False
        self.api=Mock()
        for name,value in dict(count=1,name='Test VPN',pptp=0,phase=0,active=0,connect=0,
                               accept=1,error=0,result=0,review=0).items():
            getattr(self.api,'vpn_'+name).return_value=value
        self.m=winvpn.Manager(self.api,lambda:self.now,lambda:self.nic)
        self.m.list()

    def send(self,op,**options):
        return self.m.handle(dict(op='vpn'+op,confirmed=True,**options),lambda:self.busy)

    def lost(self,wake=True,code=0):
        self.send('Dial',index=0,version=1,onWake=wake)
        self.api.vpn_phase.return_value=2
        self.m.suspend()
        self.api.vpn_phase.return_value=0
        self.api.vpn_error.return_value=code
        return self.m.resume(lambda:self.busy)

    def run_until(self,n):
        for t in range(self.now+1,n+1):
            self.now=t
            result=self.send('Status')
        return result

    def test_one_wake_only(self):
        self.assertEqual(self.lost()['remaining'],20)
        self.assertTrue(self.m.reserved())
        self.send('List')
        self.api.vpn_count.assert_called_once()
        self.run_until(19)
        self.assertEqual(self.api.vpn_connect.call_count,1)
        self.run_until(24)
        self.assertEqual(self.api.vpn_connect.call_count,2)
        self.assertFalse(self.m.reserved())

    def test_no_opt_in(self):
        self.assertEqual(self.lost(False)['phase'],0)
        self.run_until(50)
        self.api.vpn_connect.assert_called_once()

    def test_credential_error_never_retries(self):
        self.assertEqual(self.lost(code=691)['phase'],0)
        self.run_until(50)
        self.api.vpn_connect.assert_called_once()

    def test_network_review_then_l2tp(self):
        self.send('Accept')
        self.assertEqual(self.send('Dial',index=0,version=1)['phase'],5)
        self.run_until(10)
        self.nic='b'
        self.assertEqual(self.run_until(11)['remaining'],20)
        self.run_until(30)
        self.api.vpn_connect.assert_not_called()
        self.run_until(31)
        self.api.vpn_connect.assert_called_once_with(0)

    def test_cancel_wait(self):
        self.lost()
        self.send('Stop')
        self.run_until(45)
        self.api.vpn_connect.assert_called_once()

    def test_busy_and_expiry(self):
        self.lost()
        self.busy=True
        self.assertTrue(self.run_until(20)['aborted'])
        self.busy=False
        self.lost()
        self.nic=None
        self.assertTrue(self.run_until(110)['aborted'])
        self.assertEqual(self.api.vpn_connect.call_count,2)

    def test_other_vpn_cancels(self):
        self.lost()
        self.api.vpn_active.return_value=1
        self.assertTrue(self.run_until(1)['aborted'])
        self.api.vpn_connect.assert_called_once()

    def test_surviving_session_never_duplicated(self):
        self.send('Dial',index=0,version=1,onWake=True)
        self.api.vpn_phase.return_value=2
        self.m.suspend()
        self.assertEqual(self.m.resume(lambda:False)['phase'],2)
        self.run_until(50)
        self.api.vpn_connect.assert_called_once()
