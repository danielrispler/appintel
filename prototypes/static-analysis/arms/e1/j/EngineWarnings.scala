import org.apache.logging.log4j.Level
import org.apache.logging.log4j.core.{LogEvent, LoggerContext}
import org.apache.logging.log4j.core.appender.AbstractAppender
import org.apache.logging.log4j.core.config.Property
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean
import scala.jdk.CollectionConverters.*

// Joern catches exceptions in its worker pool. Observe these before a partial
// worker answer can become a rejection. Record its separate per-method RD bound.
object EngineWarnings extends AbstractAppender("e1-query-warnings", null, null, true, Property.EMPTY_ARRAY) {
  val solverError = new AtomicBoolean(false)
  private val skipped = ConcurrentHashMap.newKeySet[String]()
  private val rdLimit = """(.+) has more than \d+ definitions""".r

  override def append(event: LogEvent): Unit = {
    val msg = event.getMessage.getFormattedMessage
    if (event.getLoggerName.endsWith(".Engine") && msg.startsWith("SolveTask failed"))
      solverError.set(true)
    if (event.getLoggerName.endsWith(".ReachingDefPass")) msg match {
      case rdLimit(name) => skipped.add(name)
      case _ => ()
    }
  }

  def resetSkipped(): Unit = skipped.clear()
  def skippedMethods: Set[String] = skipped.asScala.toSet
  def attach(): Unit = {
    start()
    val context = LoggerContext.getContext(false)
    context.getConfiguration.getRootLogger.addAppender(this,Level.WARN,null)
    context.updateLoggers()
  }
}
