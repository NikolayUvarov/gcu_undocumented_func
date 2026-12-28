$ErrorActionPreference = 'Stop'
$serialId = $env:MIND_ACM_ID
if ($serialId -notmatch '^[a-zA-Z0-9]{1,64}$') { throw 'missing serial' }
$id = "USB\VID_31EF&PID_4EE0\$serialId"
$dev = @(Get-PnpDevice -PresentOnly -InstanceId $id)
if ($dev.Count -ne 1 -or $dev[0].Class -ne 'Ports' -or $dev[0].Status -ne 'OK') { throw 'wrong device' }
if ($dev[0].FriendlyName -notmatch '\((COM[0-9]+)\)$') {throw 'missing COM'}
$name=$Matches[1]
Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.IO.Ports;
using System.Threading;
public class MindComPort {
 public static int Run(string name) {
  var port = new SerialPort(name,115200,Parity.None,8,StopBits.One);
  port.Handshake = Handshake.None; port.ReadTimeout=500; port.WriteTimeout=3000;
  port.ReadBufferSize=65536; port.WriteBufferSize=65536;
  port.DtrEnable=true;port.RtsEnable=true; port.Open();
  var input=Console.OpenStandardInput();
  var output=Console.OpenStandardOutput();
  var stop=new ManualResetEvent(false);
  var worker=new Thread(delegate(){
   try { var buf=new byte[16384]; int n; while ((n=input.Read(buf,0,buf.Length))>0) port.Write(buf,0,n); }
   catch (Exception) {} finally {stop.Set();}
  });
  worker.IsBackground=true;worker.Start();
  try {
   var buf=new byte[16384];
   while (!stop.WaitOne(0) && port.IsOpen) {
    try {
     int n=port.Read(buf,0,buf.Length); if(n==0)break;
     output.Write(buf,0,n); output.Flush();
    } catch (TimeoutException) {}
   }
  } finally { port.Dispose(); }
  return 0;
 }
}
'@
[Console]::Error.WriteLine("Paired serial port ready")
exit [MindComPort]::Run($name)
