using System;
using System.Runtime.InteropServices;
using System.ComponentModel;
using System.IO;
public static class LumaTestDesktop {
  [StructLayout(LayoutKind.Sequential,CharSet=CharSet.Unicode)]
  struct StartupInfo {
    public int cb;
    public string reserved, desktop, title;
    public uint x,y,xSize,ySize,xChars,yChars,fill,flags;
    public ushort show, cbReserved;
    public IntPtr reservedPtr, hStdIn,hStdOut,hStdErr;
  }
  [StructLayout(LayoutKind.Sequential)]
  struct ProcInfo { public IntPtr process, thread; public int pid, tid; }
  [DllImport("user32.dll",CharSet=CharSet.Unicode,SetLastError=true)]
  static extern IntPtr CreateDesktop(string name, IntPtr device,IntPtr mode,uint flags, uint access,IntPtr security);
  [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desk);
  [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true)]
  static extern bool CreateProcess(string file, string args,IntPtr pAttr,IntPtr tAttr,bool inherit,uint flags,IntPtr env,string cwd, ref StartupInfo si,out ProcInfo pi);
  [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr handle,uint ms);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
  [DllImport("ntdll.dll")] static extern int NtQuerySystemInformation(int type, IntPtr buf, int size, out int length);
  [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr handle,out int code);
  class Metrics {
    internal int parent;
    internal long pws, bytes, cpu;
    internal string image;
  }
  // SYSTEM_PROCESS_INFORMATION, x64. Compare the counters against the process
  // performance provider on first use. Reading one snapshot also catches helpers
  // which exit while the parent tree is being resolved.
  static void Sample(int root, string phase, int index, System.IO.StreamWriter output, bool measureCpu) {
    if(IntPtr.Size!=8)throw new PlatformNotSupportedException("Use an x64 PowerShell process.");
    var procs=new System.Collections.Generic.Dictionary<int,Metrics>();
    int length=0, size=2<<20;
    while(true){
      IntPtr buf=Marshal.AllocHGlobal(size);
      try {
        int hr=NtQuerySystemInformation(5,buf,size,out length);
        if(hr==unchecked((int)0xC0000004)&&size<(1<<27)){size=length+(1<<20);continue;}
        if(hr!=0)throw new InvalidOperationException("Cannot query process memory: "+hr);
        int step=0;
        for(int pos=0; pos+208<=length;pos+=step){
          IntPtr row=IntPtr.Add(buf,pos);
          int pid=Marshal.ReadInt32(row,80);
          procs[pid]=new Metrics{
            parent=Marshal.ReadInt32(row,88),
            image=Marshal.ReadIntPtr(row,64)==IntPtr.Zero?"":Marshal.PtrToStringUni(Marshal.ReadIntPtr(row,64),Marshal.ReadInt16(row,56)/2),
            pws=Marshal.ReadInt64(row,8),bytes=Marshal.ReadInt64(row,200),
            // x64 SYSTEM_PROCESS_INFORMATION UserTime + KernelTime in 100 ns units.
            cpu=measureCpu ? Marshal.ReadInt64(row,40)+Marshal.ReadInt64(row,48) : 0
          };
          step=Marshal.ReadInt32(row);
          if(step<208)break;
        }
        break;
      } finally { Marshal.FreeHGlobal(buf); }
    }
    foreach(var pair in procs){
      int id=pair.Key;
      for(int n=0;n<32&&id>0&&procs.ContainsKey(id);n++){
        if(id==root){
          var q=pair.Value;
          output.Write("{0},{1},{2},{3},{4},{5},{6}",index,phase,pair.Key,q.parent,q.image,q.pws,q.bytes);
          if(measureCpu)output.Write(",{0},{1}",q.cpu,DateTime.UtcNow.Ticks);
          output.WriteLine();
          break;
        }
        id=procs[id].parent;
      }
    }
    output.Flush();
  }
  public static void Run(string file, string args, string cwd, string report, bool measure, int timeout){
    Run(file,args,cwd,report,measure,timeout,false);
  }
  public static void Run(string file,string args,string cwd,string report,bool measure,int timeout,bool awaitRelaunch){
    string name="LumaSmoke"+Guid.NewGuid().ToString("N");
    IntPtr desk=CreateDesktop(name,IntPtr.Zero,IntPtr.Zero,0,0x0087,IntPtr.Zero);
    if(desk==IntPtr.Zero)throw new Win32Exception();
    try{
      var startup=new StartupInfo { cb=Marshal.SizeOf(typeof(StartupInfo)), desktop=name };
      ProcInfo child;
      if(!CreateProcess(file,args,IntPtr.Zero,IntPtr.Zero,false,0,IntPtr.Zero,cwd,ref startup,out child)) throw new Win32Exception();
      CloseHandle(child.thread);
      try{
        Console.WriteLine("Test desktop process: "+child.pid);
        using(var writer=new System.IO.StreamWriter(System.IO.Path.Combine(report, "samples.csv"))){
          int n=0;
          bool measureCpu=args.Contains("--edge-check");
          writer.WriteLine("sample,phase,id,parent,name,pws,bytes"+(measureCpu?",cpu,ts":""));
          var timer=System.Diagnostics.Stopwatch.StartNew();
          while(WaitForSingleObject(child.process,500)==258){
            if(timer.Elapsed.TotalSeconds>timeout) throw new TimeoutException("Test did not exit");
            if(!measure)continue;
            string phase="launch";
            // Never deny write access when the app switches phases. A torn
            // marker is a transition, not an idle or calendar measurement.
            try {
              using (var marker = new FileStream(Path.Combine(report,"phase"), FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
              using (var reader = new StreamReader(marker)) phase=reader.ReadToEnd().Trim();
              if (phase.Length==0) continue;
            } catch(IOException) {}
            Sample(child.pid,phase,n++,writer,measureCpu);
          }
          int code;
          if(GetExitCodeProcess(child.process,out code)&&code!=0)throw new InvalidOperationException("Test exit code "+code);
        }
      }finally{CloseHandle(child.process);}
      // A detached installer swaps files after its parent has exited. The
      // replacement process still needs this desktop to connect to user32.
      if(awaitRelaunch){
        var clock=System.Diagnostics.Stopwatch.StartNew();
        while(!File.Exists(Path.Combine(report,"timing.json"))){
          if(clock.Elapsed.TotalSeconds>120)throw new TimeoutException("Relaunched app did not report UI results");
          System.Threading.Thread.Sleep(200);
        }
      }
    }finally{CloseDesktop(desk);}
  }
}
