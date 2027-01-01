// 自绘扫码取景页：深色 + 中文顶栏 + 返回按钮。
// 2027-01-01 真机定位：zxing-android-embedded 的 Camera1 取景层在用户设备上
// 预览可见但解码回调从不触发（barcodeResult 不来 → 无 Toast → 只能手动返回）。
// 重写为 CameraX 供帧 + zxing core 本地解码（MultiFormatReader，仅 QR，无 GMS 依赖）；
// 插件契约不变：识别 → resolve {content}，取消 → reject "cancelled"。
package dev.zencode.mobile.scanner

import android.Manifest
import android.content.pm.PackageManager
import android.os.Bundle
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.app.AppCompatActivity
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.core.content.ContextCompat
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.ChecksumException
import com.google.zxing.DecodeHintType
import com.google.zxing.FormatException
import com.google.zxing.LuminanceSource
import com.google.zxing.MultiFormatReader
import com.google.zxing.NotFoundException
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import java.util.concurrent.Executors

class ScannerBridgeActivity : AppCompatActivity() {

    private lateinit var previewView: PreviewView
    private lateinit var statusText: TextView
    private val cameraExecutor = Executors.newSingleThreadExecutor()
    private val reader = MultiFormatReader()

    @Volatile
    private var delivered = false

    // 真机定位（2027-01-01，v0.7.5）：预览正常但解码无产出时，帧数与持续异常
    // 直接显示在取景页上（此前每帧异常被 catch 成 null，完全静默）
    @Volatile
    private var frameCount = 0

    @Volatile
    private var decodeError: String? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_scanner)
        previewView = findViewById(R.id.preview_view)
        statusText = findViewById(R.id.status_text)
        findViewById<TextView>(R.id.back_button).setOnClickListener { finish() }

        reader.setHints(
            mapOf(
                DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE),
                DecodeHintType.TRY_HARDER to true,
            ),
        )

        if (ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA)
            != PackageManager.PERMISSION_GRANTED
        ) {
            statusText.text = "未获得相机权限，无法扫码"
            return
        }

        val providerFuture = ProcessCameraProvider.getInstance(this)
        providerFuture.addListener(
            {
                try {
                    val provider = providerFuture.get()
                    val preview = Preview.Builder()
                        .build()
                        .also { it.setSurfaceProvider(previewView.surfaceProvider) }
                    // 分析流显式要 1280x720：默认 640x480 下远距离 QR 模块可能过小
                    val analysis = ImageAnalysis.Builder()
                        .setResolutionSelector(
                            ResolutionSelector.Builder()
                                .setResolutionStrategy(
                                    ResolutionStrategy(
                                        android.util.Size(1280, 720),
                                        ResolutionStrategy.FALLBACK_RULE_CLOSEST_LOWER_THEN_HIGHER,
                                    ),
                                )
                                .build(),
                        )
                        .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                        .build()
                    analysis.setAnalyzer(
                        cameraExecutor,
                        ImageAnalysis.Analyzer { image -> analyze(image) },
                    )
                    provider.unbindAll()
                    provider.bindToLifecycle(this, CameraSelector.DEFAULT_BACK_CAMERA, preview, analysis)
                } catch (e: Exception) {
                    // 相机被占用 / 不支持等：在页面上可见，不静默
                    statusText.text = "相机启动失败：${e.message ?: e.javaClass.simpleName}"
                }
            },
            ContextCompat.getMainExecutor(this),
        )
    }

    // 帧分析：识别一次即停（delivered 单次闸），经主线程落定 promise
    private fun analyze(image: ImageProxy) {
        if (delivered) {
            image.close()
            return
        }
        frameCount++
        val text = try {
            decodeFrame(image)
        } catch (e: Exception) {
            // 持续异常不能静默：类名+message 透出到状态栏
            decodeError = "${e.javaClass.simpleName}: ${e.message ?: "无详情"}"
            null
        }
        image.close()
        if (text != null && !delivered) {
            delivered = true
            runOnUiThread {
                if (isFinishing) return@runOnUiThread
                // 解码触发的可见证据（真机探针沿用 0.7.3）
                Toast.makeText(this, "已识别二维码", Toast.LENGTH_SHORT).show()
                MobileScannerPlugin.emitResult(text)
                finish()
            }
        } else if (frameCount % 30 == 1) {
            val err = decodeError
            runOnUiThread {
                if (!isFinishing) {
                    statusText.text =
                        "已分析 $frameCount 帧 · ${err ?: "未识别"}"
                }
            }
        }
    }

    private fun decodeFrame(image: ImageProxy): String? {
        val data = yPlane(image)
        var source: LuminanceSource = PlanarYUVLuminanceSource(
            data, image.width, image.height,
            0, 0, image.width, image.height,
            false,
        )
        // rotationDegrees = 帧顺时针摆正所需角度；zxing 只提供逆时针 90°（rotateCounterClockwise）
        val rotation = image.imageInfo.rotationDegrees % 360
        val ccwTurns = ((360 - rotation) % 360) / 90
        repeat(ccwTurns) { source = source.rotateCounterClockwise() }
        // 仍不中再补一次 90°（跨 OEM 方向差异兜底）
        return tryDecode(source) ?: tryDecode(source.rotateCounterClockwise())
    }

    private fun tryDecode(source: LuminanceSource): String? =
        try {
            // BinaryBitmap 接收 Binarizer，亮度源经 HybridBinarizer 二值化
            reader.decodeWithState(BinaryBitmap(HybridBinarizer(source))).text
        } catch (e: NotFoundException) {
            null
        } catch (e: ChecksumException) {
            null
        } catch (e: FormatException) {
            null
        } finally {
            // decodeWithState 持有内部状态，每次解码后必须复位才能复用 reader
            reader.reset()
        }

    // Y 平面可能带 rowStride/pixelStride，非紧凑排布时逐行拷贝
    private fun yPlane(image: ImageProxy): ByteArray {
        val plane = image.planes[0]
        val buf = plane.buffer
        // Buffer 的 position 不保证为 0（复用缓冲），读取前必须归零，否则
        // 直接拷贝路径会拿到错位数据 / remaining() 不足
        buf.rewind()
        val rowStride = plane.rowStride
        val pixelStride = plane.pixelStride
        val width = image.width
        val height = image.height
        if (pixelStride == 1 && rowStride == width) {
            val arr = ByteArray(buf.remaining())
            buf.get(arr)
            return arr
        }
        val arr = ByteArray(width * height)
        for (row in 0 until height) {
            buf.position(row * rowStride)
            for (col in 0 until width) {
                arr[row * width + col] = buf.get()
                if (pixelStride > 1) buf.position(buf.position() + pixelStride - 1)
            }
        }
        return arr
    }

    // 用户取消（返回按钮/系统返回/手势）也要落定 scan promise：
    // 不发取消信号则 JS 侧永远 pending；emitResult 会清空 sink，成功路径二次调用是空操作。
    override fun finish() {
        MobileScannerPlugin.emitResult(null)
        super.finish()
    }

    override fun onDestroy() {
        super.onDestroy()
        cameraExecutor.shutdown()
    }
}
