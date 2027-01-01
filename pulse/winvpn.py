"""Single-threaded adapter for the native Windows VPN controller."""
import ctypes as C
import os
import sys
from pathlib import Path

class Manager:
    def __init__(self,dll):
        self.lib=dll
        self.items=[]
        self.selected=None
        self.version=0
        self.last=None

    def list(self):
        count=self.lib.vpn_count()
        if count<0:raise OSError('phonebook')
        self.version+=1
        self.items=[dict(name=self.lib.vpn_name(i),pptp=bool(self.lib.vpn_pptp(i))) for i in range(count)]
        return dict(items=self.items,version=self.version)

    def reserved(self):
        return bool(self.lib.vpn_phase() or self.lib.vpn_active())

    def state(self,refresh=False):
        if refresh:self.lib.vpn_poll()
        phase=self.lib.vpn_phase()
        return dict(phase=phase,result=self.lib.vpn_result(),code=self.lib.vpn_error(),
                    review=bool(self.lib.vpn_review()),name=self.selected if phase else None)

    def handle(self,q,blocked):
        op=q['op']
        if op=='vpnList':return dict(**self.list(),**self.state())
        if op=='vpnStatus':return self.state(True)
        if op=='vpnStop':self.lib.vpn_disconnect();return self.state(True)
        if op=='vpnAccept':
            if q.get('confirmed') is not True or not self.lib.vpn_accept():raise ValueError()
            return self.state()
        if op=='vpnCreate':
            if self.lib.vpn_phase():raise ValueError()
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
        result=self.lib.vpn_connect(index)
        state=self.state()
        if result:state['result']=result
        return state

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
