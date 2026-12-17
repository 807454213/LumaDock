using System;
using System.Windows.Forms;
using System.Runtime.InteropServices;
using System.Threading;

// Own the reservation in a disposable window. Explorer releases it when this HWND dies.
internal sealed class BarSpace : Form {
    [StructLayout(LayoutKind.Sequential)]
    struct Rect { public int left,top,right,bottom; }
    [StructLayout(LayoutKind.Sequential)]
    struct Data {
        public int size;
        public IntPtr hwnd;
        public uint callback,edge;
        public Rect rect;
        public IntPtr param;
    }
    [DllImport("shell32.dll")] static extern UIntPtr SHAppBarMessage(uint message,ref Data data);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int RegisterWindowMessage(string name);
    const int Callback=0x8000+127;
    readonly int taskbar=RegisterWindowMessage("TaskbarCreated");
    readonly System.Windows.Forms.Timer timer=new System.Windows.Forms.Timer{Interval=150};
    Data data;
    bool registered,allocated,closing;
    int x,y,height;
    Rect last;
    void Signal() { if(!closing){timer.Stop();timer.Start();} }
    protected override void WndProc(ref Message m) {
        if(m.Msg==taskbar && taskbar!=0){registered=allocated=false;Signal();}
        if(m.Msg==Callback && m.WParam.ToInt32()==1) Signal();
        base.WndProc(ref m);
    }
    void Remove(){
        if(registered)SHAppBarMessage(1,ref data);
        registered=allocated=false;
    }
    static bool Same(Rect a,Rect b){
        return a.top==b.top && a.bottom==b.bottom && a.left==b.left && a.right==b.right;
    }
    void Place(){
        timer.Stop();
        if(closing||height==0)return;
        if(!registered){
            data=new Data{size=Marshal.SizeOf(typeof(Data)),hwnd=Handle,callback=Callback,edge=1};
            registered=SHAppBarMessage(0,ref data)!=UIntPtr.Zero;
            if(!registered){Console.WriteLine("failed");return;}
        }
        var screen=Screen.FromPoint(new System.Drawing.Point(x,y));
        var b=screen.Bounds;
        data.rect=new Rect{left=b.Left,top=b.Top,right=b.Right,bottom=b.Bottom};
        SHAppBarMessage(2,ref data);
        data.rect.bottom=data.rect.top+height;
        if(allocated && Same(last,data.rect))return;
        if(SHAppBarMessage(3,ref data)==UIntPtr.Zero){Remove();Console.WriteLine("failed");return;}
        last=data.rect;allocated=true;
        SetBounds(last.left,last.top,last.right-last.left,last.bottom-last.top);
        Console.WriteLine("{0} {1} {2} {3}",last.left,last.top,last.right-last.left,last.bottom-last.top);
    }
    void Command(string line){
        if(line==null||line=="quit"){closing=true;timer.Stop();Remove();Application.ExitThread();return;}
        if(line=="off"){height=0;Remove();Console.WriteLine("off");return;}
        var args=line.Split(' ');
        int xx,yy,h;
        if(args.Length!=3||!Int32.TryParse(args[0],out xx)||!Int32.TryParse(args[1],out yy)||!Int32.TryParse(args[2],out h)||h<1||h>512)return;
        if(x!=xx||y!=yy)Remove();
        x=xx;y=yy;height=h;allocated=false;Place();
    }
    void Run(){
        ShowInTaskbar=false;FormBorderStyle=FormBorderStyle.None;AutoScaleMode=AutoScaleMode.None;
        var handle=Handle;
        timer.Tick+=delegate {Place();};
        ThreadPool.QueueUserWorkItem(delegate {
            try {
                string line;
                while((line=Console.ReadLine())!=null){
                    string value=line;
                    BeginInvoke(new Action(()=>Command(value)));
                    if(value=="quit")return;
                }
            } finally {if(!closing && !IsDisposed)try{BeginInvoke(new Action(()=>Command(null)));}catch(InvalidOperationException){}}
        });
        try{Application.Run();}finally{closing=true;timer.Dispose();Remove();}
    }
    [STAThread] static void Main(){
        PipeConsole.Connect();
        try{SetThreadDpiAwarenessContext(new IntPtr(-4));}catch(EntryPointNotFoundException){}
        using(var bar=new BarSpace())bar.Run();
    }
}
