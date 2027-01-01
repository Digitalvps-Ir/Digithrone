using System;
using System.IO;
using System.Windows.Forms;
using Microsoft.Web.WebView2.WinForms;
using Microsoft.Web.WebView2.Core;
using System.Runtime.InteropServices;
[assembly: System.Reflection.AssemblyTitle("DigiThrone")]
[assembly: System.Reflection.AssemblyProduct("DigiThrone")]
[assembly: System.Reflection.AssemblyProduct("DigiThrone")]
[assembly: System.Reflection.AssemblyTitle("DigiThrone")]
[assembly: System.Reflection.AssemblyCompany("DigitalVPS")]
[assembly: System.Reflection.AssemblyFileVersion("3.0.3.0")]
[assembly: System.Reflection.AssemblyVersion("3.0.3.0")]
class Pulse : Form {
 [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
 WebView2 web=new WebView2();
 System.Diagnostics.Process worker;
 const string home="https://pulse.example/Pulse.html";
 [STAThread] static void Main(){
 bool first;using(var mutex=new System.Threading.Mutex(true,@"Local\DigiThronePulseDesktop261",out first)){if(!first)return;
 SetProcessDPIAware();Application.EnableVisualStyles();Application.Run(new Pulse());}
 }
 Pulse(){
 Text="DigiThrone 3.0.3";
 Icon=System.Drawing.Icon.ExtractAssociatedIcon(Application.ExecutablePath);
 StartPosition=FormStartPosition.CenterScreen;
 var area=Screen.PrimaryScreen.WorkingArea;
 Width=Math.Min(1380,area.Width-24);Height=Math.Min(880,area.Height-24);
 web.Dock=DockStyle.Fill;Controls.Add(web);Shown+=StartPreview;
 }
 protected override void WndProc(ref Message m){
 base.WndProc(ref m);
 // Forward native suspend and resume events only to this window’s worker.
 if(m.Msg==0x218&&(m.WParam.ToInt64()==4||m.WParam.ToInt64()==18)&&worker!=null){
 try{if(!worker.HasExited)worker.StandardInput.WriteLine(m.WParam.ToInt64()==4?"suspend":"resume");}
 catch(IOException){}catch(InvalidOperationException){}
 }
 }
 async void StartPreview(object sender,EventArgs args){
 try{
 string profile=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"DigiThronePulseDesktop","WebView2");
 var env=await CoreWebView2Environment.CreateAsync(null,profile,null);
 await web.EnsureCoreWebView2Async(env);
 var core=web.CoreWebView2;
 core.SetVirtualHostNameToFolderMapping("pulse.example",Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"web"),CoreWebView2HostResourceAccessKind.Deny);
 core.Settings.AreBrowserAcceleratorKeysEnabled=false;core.Settings.AreDevToolsEnabled=false;core.Settings.AreDefaultContextMenusEnabled=false;
 core.NavigationStarting+=(s,e)=>{if(e.Uri!=home+"#fa"&&e.Uri!=home)e.Cancel=true;};
 core.NewWindowRequested+=(s,e)=>e.Handled=true;
 core.PermissionRequested+=(s,e)=>e.State=CoreWebView2PermissionState.Deny;
 core.WebMessageReceived+=(s,e)=>{
 if(e.Source!=home+"#fa" && e.Source!=home)return;
 string msg=e.TryGetWebMessageAsString();
 if(msg=="pickExe" || msg=="runningApps"){
 BeginInvoke((Action)(()=>{
 if(IsDisposed)return;
 var files=new System.Collections.Generic.SortedSet<string>(StringComparer.OrdinalIgnoreCase);
 if(msg=="pickExe"){
 using(var picker=new OpenFileDialog{Filter="Windows applications (*.exe)|*.exe",Multiselect=true,RestoreDirectory=true,CheckFileExists=true}){
 if(picker.ShowDialog(this)==DialogResult.OK)foreach(var file in picker.FileNames)if(String.Equals(Path.GetExtension(file),".exe",StringComparison.OrdinalIgnoreCase))files.Add(file);
 }
 }else{
 int session=System.Diagnostics.Process.GetCurrentProcess().SessionId;
 foreach(var proc in System.Diagnostics.Process.GetProcesses())using(proc){
 try{if(proc.SessionId==session)files.Add(proc.ProcessName+".exe");}catch(System.ComponentModel.Win32Exception){}catch(InvalidOperationException){}
 }
 }
 if(!IsDisposed)core.PostWebMessageAsString(msg+":"+String.Join("\n",files));
 }));
 return;
 }
 if(msg=="init"){
 if(worker!=null)return;
 var info=new System.Diagnostics.ProcessStartInfo(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"PulseBridge.exe"));
 info.WorkingDirectory=AppDomain.CurrentDomain.BaseDirectory;
 info.UseShellExecute=false;info.CreateNoWindow=true;info.RedirectStandardInput=true;info.RedirectStandardOutput=true;info.RedirectStandardError=true;
 worker=new System.Diagnostics.Process();worker.StartInfo=info;
 worker.OutputDataReceived+=(p,a)=>{
 if(IsDisposed||!IsHandleCreated)return;
 try{BeginInvoke((Action)(()=>{if(!IsDisposed)core.PostWebMessageAsJson(a.Data??"{\"offline\":true}");}));}catch(InvalidOperationException){}
 };
 worker.ErrorDataReceived+=(p,a)=>{};
 try{worker.Start();worker.BeginOutputReadLine();worker.BeginErrorReadLine();}catch(Exception){worker=null;core.PostWebMessageAsJson("{\"offline\":true}");}
 }else if(worker!=null&&!worker.HasExited&&msg.Length<=131072&&System.Text.RegularExpressions.Regex.IsMatch(msg,@"^(test(:[0-9]+)?|start:[0-9]+:(local|native|system|tun|reuse)|save:[a-z0-9_]+:([a-z0-9_]+)|stop|stats|check|workspace:[A-Za-z0-9+/=]+)$")){
 try{worker.StandardInput.WriteLine(msg);}catch(IOException){}
 }
 };
 FormClosing+=(s,e)=>{if(worker!=null&&!worker.HasExited){try{worker.StandardInput.Close();}catch(IOException){}}};
 core.Navigate(home+"#fa");
 }catch(Exception ex){if(!IsDisposed){MessageBox.Show(ex.Message,Text);Close();}}
 }
}
