// 透明扫码桥：承载 zxing 的 ActivityResultLauncher（自身生命周期合法注册），
// onCreate 立即发起扫码，结果经静态回调交还插件后 finish。
package dev.zencode.mobile.scanner

import android.os.Bundle
import androidx.appcompat.app.AppCompatActivity
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions

class ScannerBridgeActivity : AppCompatActivity() {

    private val scanLauncher =
        registerForActivityResult(ScanContract()) { result ->
            MobileScannerPlugin.emitResult(result.contents)
            finish()
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val options = ScanOptions().apply {
            setDesiredBarcodeFormats(ScanOptions.QR_CODE)
            setPrompt("将 ZenCode 二维码对准取景框")
            setBeepEnabled(false)
            setOrientationLocked(true)
        }
        scanLauncher.launch(options)
    }
}
