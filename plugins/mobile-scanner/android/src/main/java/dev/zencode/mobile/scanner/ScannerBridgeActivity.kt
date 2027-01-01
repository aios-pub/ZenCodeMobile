// 自绘扫码取景页：深色 + 中文顶栏 + 返回按钮，替代 zxing embedded 默认取景页样式。
// 解码/权限/生命周期由 zxing 的 CaptureManager 托管；识别结果经静态回调交还插件。
package dev.zencode.mobile.scanner

import android.os.Bundle
import androidx.appcompat.app.AppCompatActivity
import com.journeyapps.barcodescanner.BarcodeCallback
import com.journeyapps.barcodescanner.BarcodeResult
import com.journeyapps.barcodescanner.CaptureManager
import com.journeyapps.barcodescanner.DecoratedBarcodeView

class ScannerBridgeActivity : AppCompatActivity() {

    private lateinit var barcodeView: DecoratedBarcodeView
    private lateinit var captureManager: CaptureManager

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_scanner)
        barcodeView = findViewById(R.id.barcode_view)
        findViewById<android.widget.TextView>(R.id.back_button).setOnClickListener { finish() }

        barcodeView.decodeContinuous(object : BarcodeCallback {
            override fun barcodeResult(result: BarcodeResult) {
                val text = result.text ?: return
                barcodeView.pauseAndWait()
                // 真机定位（2027-01-01）：「解码是否触发」是关键分叉点——
                // Toast 是可见证据；若用户扫码后从未见过此提示，说明 zxing 解码未发生
                android.widget.Toast.makeText(this@ScannerBridgeActivity, "已识别二维码", android.widget.Toast.LENGTH_SHORT).show()
                MobileScannerPlugin.emitResult(text)
                finish()
            }
        })

        captureManager = CaptureManager(this, barcodeView)
        // 用中文状态文案替代 zxing 内置英文提示（StatusView 位于取景框下方）
        barcodeView.setStatusText("将电脑端远程控制二维码对准取景框")
        captureManager.decode()
    }

    // 用户取消（返回按钮/系统返回/手势）也要落定 scan promise：
    // 不发取消信号则 JS 侧永远 pending；emitResult 会清空 sink，成功路径二次调用是空操作。
    override fun finish() {
        MobileScannerPlugin.emitResult(null)
        super.finish()
    }

    override fun onResume() {
        super.onResume()
        captureManager.onResume()
    }

    override fun onPause() {
        super.onPause()
        captureManager.onPause()
    }

    override fun onDestroy() {
        super.onDestroy()
        captureManager.onDestroy()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        captureManager.onSaveInstanceState(outState)
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        captureManager.onRequestPermissionsResult(requestCode, permissions, grantResults)
    }
}
