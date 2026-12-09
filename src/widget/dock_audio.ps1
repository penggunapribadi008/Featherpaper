$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[System.Text.Encoding]::UTF8
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
namespace FeatherAudio {
[ComImport,Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface Enumerator {
 void EnumAudioEndpoints(int flow,uint state,out Collection devices); void GetDefaultAudioEndpoint(int flow,int role,out Device device); void GetDevice([MarshalAs(UnmanagedType.LPWStr)] string id,out Device device); void RegisterEndpointNotificationCallback(IntPtr p); void UnregisterEndpointNotificationCallback(IntPtr p);
}
[ComImport,Guid("0BD7A1BE-7A1A-44DB-8397-C0A3DCD5F4D0"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface Collection {void GetCount(out uint count); void Item(uint index,out Device device);}
[ComImport,Guid("D666063F-1587-4E43-81F1-B948E807363F"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface Device {void Activate(ref Guid iid,uint context,IntPtr args,[MarshalAs(UnmanagedType.IUnknown)] out object obj); void OpenPropertyStore(uint access,out Store store); void GetId([MarshalAs(UnmanagedType.LPWStr)] out string id); void GetState(out uint state);}
[StructLayout(LayoutKind.Sequential)] struct Key {public Guid fmtid;public uint pid;}
[StructLayout(LayoutKind.Explicit,Size=24)] struct Variant {[FieldOffset(0)] public ushort vt;[FieldOffset(8)] public IntPtr ptr;}
[ComImport,Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface Store {void GetCount(out uint count);void GetAt(uint i,out Key key);void GetValue(ref Key key,out Variant value);void SetValue(ref Key key,ref Variant value);void Commit();}
[ComImport,Guid("5CDF2C82-841E-4546-9722-0CF74078229A"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface Volume {void RegisterControlChangeNotify(IntPtr p);void UnregisterControlChangeNotify(IntPtr p);void GetChannelCount(out uint n);void SetMasterVolumeLevel(float v,ref Guid g);void SetMasterVolumeLevelScalar(float v,ref Guid g);void GetMasterVolumeLevel(out float v);void GetMasterVolumeLevelScalar(out float v);}
// IPolicyConfig is an undocumented Explorer-compatible interface. Failure is surfaced to the UI.
[ComImport,Guid("F8679F50-850A-41CF-9C72-430F290290C8"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface Policy {void GetMixFormat();void GetDeviceFormat();void ResetDeviceFormat();void SetDeviceFormat();void GetProcessingPeriod();void SetProcessingPeriod();void GetShareMode();void SetShareMode();void GetPropertyValue();void SetPropertyValue();[PreserveSig] int SetDefaultEndpoint([MarshalAs(UnmanagedType.LPWStr)] string id,int role);void SetEndpointVisibility();}
public class Endpoint {public string id {get;set;} public string name {get;set;} public bool active {get;set;}}
public class Result {public Endpoint[] items {get;set;} public int value {get;set;}}
public static class Audio {
[DllImport("ole32.dll")] static extern int PropVariantClear(ref Variant v);
static Enumerator Open(){return (Enumerator)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")));}
static void Release(object o){if(o!=null && Marshal.IsComObject(o))Marshal.ReleaseComObject(o);}
static Volume Vol(Device d){Guid g=new Guid("5CDF2C82-841E-4546-9722-0CF74078229A");object o;d.Activate(ref g,23,IntPtr.Zero,out o);return (Volume)o;}
public static Result List(){Enumerator e=Open();Collection c=null;Device def=null;Volume vol=null;try{string current="";int value=0;try{e.GetDefaultAudioEndpoint(0,1,out def);def.GetId(out current);vol=Vol(def);float v;vol.GetMasterVolumeLevelScalar(out v);value=(int)Math.Round(v*100);}catch(COMException){}e.EnumAudioEndpoints(0,1,out c);uint n;c.GetCount(out n);List<Endpoint> list=new List<Endpoint>();for(uint i=0;i<n;i++){Device d=null;Store store=null;try{c.Item(i,out d);string id;d.GetId(out id);d.OpenPropertyStore(0,out store);Key k=new Key{fmtid=new Guid("A45C254E-DF1C-4EFD-8020-67D146A850E0"),pid=14};Variant prop;store.GetValue(ref k,out prop);string name;try{name=prop.vt==31?Marshal.PtrToStringUni(prop.ptr):id;}finally{PropVariantClear(ref prop);}list.Add(new Endpoint{id=id,name=name,active=id==current});}finally{Release(store);Release(d);}}return new Result{items=list.ToArray(),value=value};}finally{Release(vol);Release(def);Release(c);Release(e);}}
public static void SetVolume(int value){Enumerator e=Open();Device d=null;Volume vol=null;try{e.GetDefaultAudioEndpoint(0,1,out d);vol=Vol(d);Guid g=Guid.Empty;vol.SetMasterVolumeLevelScalar(value/100f,ref g);}finally{Release(vol);Release(d);Release(e);}}
public static void Select(string id){Enumerator e=Open();Device d=null;object p=null;try{e.GetDevice(id,out d);uint state;d.GetState(out state);if(state!=1)throw new InvalidOperationException("Audio endpoint inactive");p=Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("870AF99C-171D-4F9E-AF0D-E63DF40C2BC9")));Policy policy=(Policy)p;for(int i=0;i<3;i++)Marshal.ThrowExceptionForHR(policy.SetDefaultEndpoint(id,i));}finally{Release(p);Release(d);Release(e);}}
}
}
'@
