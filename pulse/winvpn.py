"""Single-threaded adapter for the native Windows VPN controller."""
import ctypes as C
import os
import sys, time, math
from pathlib import Path

def network_key():
    import uplinks
    return tuple(sorted((n['id'],r['family'],r['ip'],r['gateway'])
                        for n in uplinks.inventory() for r in n['routes']))

class Manager:
    def __init__(self,dll,clock=time.monotonic,network=None):
        self.lib=dll
        self.items=[]
        self.selected=None
        self.version=0
        self.clock=clock
        self.network=network or network_key
        self.choice=None
        self.on_wake=False
        self.suspended=False
        self.wake_until=None
        self.waiting=None
        self.cooldown=0

    def list(self):
        # The DLL retains validated Entry objects. Freeze their index mapping
        # while any connection or delayed action still refers to that list.
        if self.waiting or self.lib.vpn_phase() or self.suspended:
            return dict(items=self.items,version=self.version)
        count=self.lib.vpn_count()
        if count<0:raise OSError('phonebook')
        self.version+=1
        self.items=[dict(name=self.lib.vpn_name(i),pptp=bool(self.lib.vpn_pptp(i))) for i in range(count)]
        return dict(items=self.items,version=self.version)

    def reserved(self):
        return bool(self.waiting or self.suspended or self.lib.vpn_phase() or self.lib.vpn_active())

    def cancel(self):
        self.on_wake=False
        self.suspended=False
        self.waiting=None
        self.wake_until=None

    def suspend(self):
        if self.waiting:
            self.cancel()
            return
        self.suspended=bool(self.on_wake and self.choice is not None and self.lib.vpn_phase()==2)
        self.wake_until=None

    def resume(self,blocked):
        if self.suspended:
            self.suspended=False
            self.wake_until=self.clock()+30
        return self.poll(blocked)

    def state(self):
        phase=self.lib.vpn_phase()
        return dict(phase=5 if self.waiting else phase,result=self.lib.vpn_result(),
                    code=self.lib.vpn_error(),review=bool(self.lib.vpn_review()),
                    name=self.selected if phase or self.waiting else None,
                    remaining=self.waiting['remaining'] if self.waiting else 0)

    def queue(self,delay):
        self.waiting=dict(deadline=self.clock()+90,delay=delay,remaining=delay,
                          network=None,since=None,previous=None)
        self.wake_until=None
        self.suspended=False

    def dial(self):
        self.waiting=None
        result=self.lib.vpn_connect(self.choice)
        state=self.state()
        if result:
            self.cancel()
            state['result']=result
        return state

    def advance(self,blocked):
        now=self.clock()
        wait=self.waiting
        if now>=wait['deadline'] or self.lib.vpn_phase() or self.lib.vpn_active():
            self.cancel()
            return dict(self.state(),aborted=True)
        try:key=self.network()
        except OSError:key=None
        if (not key or key!=wait['network'] or wait['previous'] is None or
                now-wait['previous']>5):
            wait.update(network=key,since=now)
        wait['previous']=now
        wait['remaining']=max(0,math.ceil(wait['delay']-(now-wait['since'])))
        if key and not wait['remaining']:
            # Native dial rechecks the entry, saved credentials and exclusive lease.
            if blocked():
                self.cancel()
                return dict(self.state(),aborted=True)
            return self.dial()
        return self.state()

    def poll(self,blocked):
        if self.waiting:return self.advance(blocked)
        self.lib.vpn_poll()
        phase=self.lib.vpn_phase()
        if self.wake_until is not None:
            if self.clock()>=self.wake_until or phase==4:
                self.wake_until=None
            elif phase==0 and self.on_wake and self.lib.vpn_error() in (0,6,2250,619,629):
                self.on_wake=False
                self.queue(6 if self.items[self.choice]['pptp'] else 20)
                return self.advance(blocked)
        if not phase and not self.suspended:self.cancel()
        return self.state()

    def handle(self,q,blocked):
        op=q['op']
        if op=='vpnList':return dict(**self.list(),**self.state())
        if op=='vpnStatus':return self.poll(blocked)
        if op=='vpnStop':
            self.cancel()
            self.lib.vpn_disconnect()
            return self.poll(blocked)
        if op=='vpnAccept':
            if q.get('confirmed') is not True or not self.lib.vpn_accept():raise ValueError()
            self.cancel()
            self.cooldown=self.clock()+20
            return self.state()
        if op=='vpnCreate':
            if self.waiting or self.suspended or self.lib.vpn_phase():raise ValueError()
            fields=[q[k] for k in ['name','server','user','password','key']]
            if any(not isinstance(x,str) or '\x00' in x for x in fields):raise ValueError()
            if q.get('protocol') not in ('pptp','l2tp'):raise ValueError()
            ret=self.lib.vpn_create(*fields[:2],int(q['protocol']=='pptp'),*fields[2:],int(q.get('full') is True))
            if ret:return dict(createError=ret)
            return dict(created=True,**self.list(),**self.state())
        if op!='vpnDial' or q.get('confirmed') is not True:raise ValueError()
        index=q['index']
        if type(index)!=int or not 0<=index<len(self.items) or q['version']!=self.version:raise ValueError()
        if blocked() or self.reserved():return dict(conflict=True)
        self.selected=self.items[index]['name']
        self.choice=index
        self.on_wake=q.get('onWake') is True
        if not self.items[index]['pptp'] and self.clock()<self.cooldown:
            self.queue(20)
            return self.advance(blocked)
        return self.dial()

def open_manager():
    base=Path(sys.executable if getattr(sys,'frozen',False) else __file__).resolve().parent
    if not getattr(sys,'frozen',False):base=base/'out'
    api=C.WinDLL(str(base/'PulseRas.dll'))
    api.vpn_name.restype=C.c_wchar_p
    api.vpn_name.argtypes=api.vpn_pptp.argtypes=api.vpn_connect.argtypes=[C.c_uint]
    w=C.c_wchar_p
    api.vpn_create.argtypes=[w,w,C.c_int,w,w,w,C.c_int]
    for name in ('vpn_poll','vpn_disconnect','vpn_shutdown'):getattr(api,name).restype=None
    return Manager(api)
