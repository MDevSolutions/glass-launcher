import java.net.*;
import java.util.*;

// Java connectivity test: for every address prints the selected proxy and the result of a HEAD request.
public class NetTest {
    public static void main(String[] args) {
        System.out.println("java.version=" + System.getProperty("java.version")
            + " useSystemProxies=" + System.getProperty("java.net.useSystemProxies")
            + " preferIPv4Stack=" + System.getProperty("java.net.preferIPv4Stack"));
        for (String u : args) {
            long t = System.currentTimeMillis();
            try {
                URI uri = new URI(u);
                List<Proxy> px = ProxySelector.getDefault().select(uri);
                String host = uri.getHost();
                String ips;
                try { ips = Arrays.toString(InetAddress.getAllByName(host)); } catch (Exception e) { ips = "DNS: " + e; }
                HttpURLConnection c = (HttpURLConnection) uri.toURL().openConnection();
                c.setConnectTimeout(8000);
                c.setReadTimeout(8000);
                c.setRequestMethod("HEAD");
                int code = c.getResponseCode();
                System.out.println("OK   " + u + " -> HTTP " + code + " " + (System.currentTimeMillis() - t) + " ms  proxy=" + px + "  ip=" + ips);
            } catch (Exception e) {
                System.out.println("FAIL " + u + " -> " + e + " " + (System.currentTimeMillis() - t) + " ms");
            }
        }
    }
}
