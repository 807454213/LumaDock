using System;
using System.Runtime.InteropServices;
using System.Drawing;
class HitTest {
 [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point position);
 [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);
 [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hwnd,ref Point position);
 [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr value);
 static void Main(string[] args){
   SetThreadDpiAwarenessContext(new IntPtr(-4));
   var root=new IntPtr(long.Parse(args[0])); var p=new Point(int.Parse(args[1]),int.Parse(args[2]));
   ClientToScreen(root,ref p);
   int w=int.Parse(args[3]),h=int.Parse(args[4]),hits=0;
   for(int i=0;i<w;i++)for(int j=0;j<h;j++)
     if(GetAncestor(WindowFromPoint(new Point(p.X+i,p.Y+j)),2)==root)hits++;
   Console.WriteLine(hits+"/"+(w*h));
 }
}
