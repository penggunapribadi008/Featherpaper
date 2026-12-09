$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[System.Text.Encoding]::UTF8
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Text;
public static class FeatherTray {
 public class Item { public string name {get;set;} public string png {get;set;} public string key {get;set;} }
 delegate bool EnumProc(IntPtr h, IntPtr p);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindow(string cls,string name);
 [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h,EnumProc fn,IntPtr p);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h,StringBuilder s,int n);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h,StringBuilder s,int n);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
 [DllImport("user32.dll", SetLastError=true)] static extern IntPtr SendMessageTimeout(IntPtr h,uint msg,IntPtr wp,IntPtr lp,uint flags,uint timeout,out IntPtr result);
 [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h,uint msg,IntPtr wp,IntPtr lp);
 [DllImport("user32.dll")] static extern IntPtr CopyIcon(IntPtr h);
 [DllImport("user32.dll")] static extern bool DestroyIcon(IntPtr h);
 [DllImport("kernel32.dll",SetLastError=true)] static extern IntPtr OpenProcess(uint access,bool inherit,uint pid);
 [DllImport("kernel32.dll",SetLastError=true)] static extern IntPtr VirtualAllocEx(IntPtr h,IntPtr addr,UIntPtr n,uint typ,uint protect);
 [DllImport("kernel32.dll")] static extern bool VirtualFreeEx(IntPtr h,IntPtr addr,UIntPtr n,uint typ);
 [DllImport("kernel32.dll")] static extern bool ReadProcessMemory(IntPtr h,IntPtr addr,byte[] buf,UIntPtr n,out UIntPtr read);
 [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
 static bool Msg(IntPtr h,uint m,IntPtr w,IntPtr l,out IntPtr result) {return SendMessageTimeout(h,m,w,l,2,400,out result)!=IntPtr.Zero;}
 static bool Read(IntPtr h,IntPtr addr,byte[] b){UIntPtr read;return ReadProcessMemory(h,addr,b,(UIntPtr)(uint)b.Length,out read)&&read.ToUInt64()==(ulong)b.Length;}
 static IntPtr Ptr(byte[] b,int offset){return IntPtr.Size==8?new IntPtr(BitConverter.ToInt64(b,offset)):new IntPtr(BitConverter.ToInt32(b,offset));}
 public static Item[] List(){
  bool ignored;
  return Enumerate(null, false, out ignored);
 }
 public static bool Click(string key, bool right){
  bool clicked;
  Enumerate(key, right, out clicked);
  return clicked;
 }
 static Item[] Enumerate(string key, bool right, out bool clicked){
  clicked=false;
  // Legacy Explorer overflow toolbar only. Windows 11 XAML is not this protocol.
  IntPtr overflow=FindWindow("NotifyIconOverflowWindow",null);
  var result=new List<Item>(); if(overflow==IntPtr.Zero)return result.ToArray();
  var bars=new List<IntPtr>(); EnumChildWindows(overflow,delegate(IntPtr h,IntPtr p){var s=new StringBuilder(128);GetClassName(h,s,128);if(s.ToString()=="ToolbarWindow32")bars.Add(h);return true;},IntPtr.Zero);
  foreach(var bar in bars){uint pid;GetWindowThreadProcessId(bar,out pid);IntPtr proc=OpenProcess(0x0018,false,pid);if(proc==IntPtr.Zero)continue;
   IntPtr mem=IntPtr.Zero;try{mem=VirtualAllocEx(proc,IntPtr.Zero,(UIntPtr)64u,0x3000,4);if(mem==IntPtr.Zero)continue;IntPtr count;if(!Msg(bar,0x418,IntPtr.Zero,IntPtr.Zero,out count))continue;
    for(int i=0;i<Math.Min(128,count.ToInt64());i++){IntPtr ok;if(!Msg(bar,0x417,new IntPtr(i),mem,out ok)||ok==IntPtr.Zero)continue;
     byte[] button=new byte[IntPtr.Size==8?32:20];if(!Read(proc,mem,button))continue;IntPtr data=Ptr(button,IntPtr.Size==8?16:12);if(data==IntPtr.Zero)continue;
     byte[] tray=new byte[IntPtr.Size==8?32:24];if(!Read(proc,data,tray))continue;
     IntPtr hwnd=Ptr(tray,0);
     uint id=BitConverter.ToUInt32(tray,IntPtr.Size);
     uint callback=BitConverter.ToUInt32(tray,IntPtr.Size+4);
     string iconKey=hwnd.ToInt64().ToString("x")+":"+id.ToString("x")+":"+callback.ToString("x");
     if(key!=null){
      if(key!=iconKey || hwnd==IntPtr.Zero || callback<0x400 || callback>0xffff)continue;
      var uid=new IntPtr(unchecked((int)id));
      PostMessage(hwnd,callback,uid,new IntPtr(right?0x204:0x201));
      clicked=PostMessage(hwnd,callback,uid,new IntPtr(right?0x205:0x202));
      return result.ToArray();
     }
     IntPtr icon=CopyIcon(Ptr(tray,IntPtr.Size==8?24:20));if(icon==IntPtr.Zero)continue;
     try{using(var src=Icon.FromHandle(icon))using(var bmp=src.ToBitmap())using(var stream=new MemoryStream()){bmp.Save(stream,ImageFormat.Png);var text=new StringBuilder(256);GetWindowText(hwnd,text,256);string name=text.ToString();if(String.IsNullOrWhiteSpace(name)){uint owner;GetWindowThreadProcessId(hwnd,out owner);try{name=System.Diagnostics.Process.GetProcessById((int)owner).ProcessName;}catch{name="Tray";}}result.Add(new Item{name=name,png=Convert.ToBase64String(stream.ToArray()),key=iconKey});}}catch{}finally{DestroyIcon(icon);}
    }
   }finally{if(mem!=IntPtr.Zero)VirtualFreeEx(proc,mem,UIntPtr.Zero,0x8000);CloseHandle(proc);}
  }return result.ToArray();
 }
}
'@
if ($trayKey) {
    if (-not [FeatherTray]::Click($trayKey, $trayRight)) { throw 'Ikon tray sudah tidak tersedia.' }
    '{}'
} else {
    @{items=@([FeatherTray]::List())} | ConvertTo-Json -Depth 4 -Compress
}
