import io.joern.console.FrontendConfig
import io.joern.console.cpgcreation.JsSrcCpgGenerator
import io.joern.dataflowengineoss.DefaultSemantics
import io.joern.dataflowengineoss.language.*
import io.joern.dataflowengineoss.queryengine.{E1Bounds, EngineConfig, EngineContext}
import io.joern.joerncli.CpgBasedTool
import io.joern.x2cpg.X2Cpg
import io.joern.dataflowengineoss.layers.dataflows.{OssDataFlow, OssDataFlowOptions}
import io.shiftleft.codepropertygraph.generated.Cpg
import io.shiftleft.codepropertygraph.generated.nodes.*
import io.shiftleft.semanticcpg.language.*
import io.shiftleft.semanticcpg.layers.LayerCreatorContext
import java.nio.file.{Files, Path}
import scala.collection.mutable
import scala.math.Ordering.Implicits.*
import scala.util.control.NonFatal
import ujson.{Arr, Obj, Value}

class Queries(cpg: Cpg, root: Path, limit: Int,
              ctx: EngineContext, skipped: Set[String]) {
  private class Source(text: String) {
    val lines = text.split("\\n", -1)
    private val kitStarts = lines.scanLeft(0)((n,s) => n+s.length+1).dropRight(1)
    private val babelStarts = (Seq(0) ++ "\\r\\n|[\\n\\r\\u2028\\u2029]".r.findAllMatchIn(text).map(_.end)).toArray
    def point(line: Int, offset: Int): Option[(Int,Int)] =
      babelStarts.lift(line-1).filter(_ => offset >= 0).map(_+offset).filter(_ <= text.length).map { pos =>
        val idx = java.util.Arrays.binarySearch(kitStarts,pos)
        val row = if (idx >= 0) idx else -idx-2
        (row+1, 1+text.codePointCount(kitStarts(row),pos))
      }
  }
  private val sources = mutable.Map.empty[String,Source]
  private val fileNodes = mutable.Map.empty[String, List[CfgNode]]
  private def source(path: String) = sources.getOrElseUpdate(path, {
    val file = root.resolve(path).normalize()
    require(file.startsWith(root))
    new Source(Files.readString(file))
  })

  // Babel lines admit lone CR and JS line separators. Kit lines split only on LF.
  private def location(n: AstNode): Option[(String, Int, Int)] = n match {
    case cfg: CfgNode =>
      for {
        line <- n.lineNumber
        offset <- n.columnNumber
        path = cfg.method.filename
        if path != "<empty>" && path != "<unknown>"
        pt <- source(path).point(line,offset)
      } yield (path, pt._1, pt._2)
    case _ => None
  }

  private def realArgument(n: Expression): Boolean =
    n.argumentIndex > 0 && n.inCall.exists(c => !c.name.startsWith("<operator>.") || c.name == "<operator>.new")

  private def propertyValue(n: Expression): Boolean =
    n.argumentIndex == 2 && n.inCall.exists(c => c.name == "<operator>.assignment" &&
      c.argument.exists {
        case lhs: Call => lhs.argumentIndex == 1 && Set("<operator>.fieldAccess","<operator>.indexAccess")(lhs.name)
        case _ => false
      })

  def anchors(endpoint: Value): List[CfgNode] = {
    val span = endpoint("span")
    val path = span("path").str
    val begin = (span("sl").num.toInt, span("sc").num.toInt)
    val end = (span("el").num.toInt, span("ec").num.toInt)
    val nodes = fileNodes.getOrElseUpdate(path, cpg.method.filter(_.filename == path)
      .ast.collect { case n: CfgNode => n }.toList.distinct)
    val possible = nodes.flatMap { n =>
      val eligible = (endpoint("kind").str, n) match {
        case ("parameter" | "action_parameter", p: MethodParameterIn) => p.index > 0
        case ("call_argument", x: Expression) => realArgument(x)
        case ("argument_property", x: Expression) => propertyValue(x)
        case ("expression" | "jsx_field", x: Expression) =>
          !x.isInstanceOf[FieldIdentifier] && !x.isInstanceOf[MethodRef]
        case _ => false
      }
      if (!eligible) None
      else location(n).collect { case (_, l, c) if (l,c) >= begin && (l,c) < end => (n,l,c) }
    }
    if (possible.isEmpty) return Nil
    val text = source(path).lines
    val parts = (begin._1 to end._1).map { l =>
      val t = text(l-1)
      val i = if (l == begin._1) t.offsetByCodePoints(0,begin._2-1) else 0
      val j = if (l == end._1) t.offsetByCodePoints(0,end._2-1) else t.length
      t.substring(i,j)
    }
    val exact = parts.mkString("\n")
    // Prefer the represented expression over synthetic temps and nested receiver nodes.
    // A nested argument of a receiver expression cannot stand in for a missing
    // sink root. Babel may put the root after leading parentheses or whitespace.
    val aligned = possible.filter { case (_,l,c) =>
      val prefix = (begin._1 to l).map { line =>
        val t = text(line-1)
        val from = if (line == begin._1) t.offsetByCodePoints(0,begin._2-1) else 0
        val to = if (line == l) t.offsetByCodePoints(0,c-1) else t.length
        t.substring(from,to)
      }.mkString("\n")
      prefix.forall(ch => ch.isWhitespace || ch == '(') ||
        (Set("parameter","action_parameter")(endpoint("kind").str) && prefix.trim == "...")
    }
    if (aligned.isEmpty) return Nil
    val sameCode = aligned.filter(_._1.code == exact)
    val pool = if (sameCode.nonEmpty) sameCode else aligned
    val first = pool.map(x => (x._2,x._3)).min
    val atStart = pool.collect { case (n,l,c) if (l,c) == first => n }
    atStart.filterNot(n => n._astIn.exists(atStart.contains)).sortBy(_.id)
  }

  def answer(q: Value, src: List[CfgNode], dst: List[CfgNode]): Value = {
    val row = Obj("candidate_id" -> q("candidate_id"), "paths" -> Arr(), "prefilter_hits" -> 0,
                  "source_nodes" -> src.size, "sink_nodes" -> dst.size)
    if (src.isEmpty || dst.isEmpty) {
      row("outcome") = "unknown"
      row("unknown_reason") = "missing_anchor"
      return row
    }
    if ((src ++ dst).exists(n => skipped(n.method.fullName))) {
      row("outcome") = "unknown"
      row("unknown_reason") = "bound_hit"
      return row
    }
    EngineWarnings.solverError.set(false)
    E1Bounds.hit.set(false)
    val flows = dst.reachableByFlows(src)(using ctx).toList
    row("prefilter_hits") = flows.size
    val anchored = flows.filter(p => p.elements.headOption.exists(src.contains) && p.elements.lastOption.exists(dst.contains))
    val paths = anchored.map(_.elements.map(n => location(n) match {
      case Some((file,line,col)) => Obj("path" -> file, "line" -> line, "col" -> col)
      case None => Obj("path" -> "<unlocated>", "line" -> 0, "col" -> 0)
    })).sortBy(p => ujson.write(p))
    row("paths") = Arr.from(paths.take(limit).map(Arr.from(_)))
    val bounded = E1Bounds.hit.get || paths.size > limit
    row("bound_hit") = bounded
    if (EngineWarnings.solverError.get) {
      row("outcome") = "unknown"
      row("unknown_reason") = "error"
    } else if (paths.size > limit || (bounded && paths.isEmpty)) {
      row("outcome") = "unknown"
      row("unknown_reason") = "bound_hit"
    } else row("outcome") = if (paths.nonEmpty) "confirmed" else "not_confirmed"
    row
  }
}

object Query {
  def main(args: Array[String]): Unit = {
    EngineWarnings.attach()
    val spec = ujson.read(Files.readString(Path.of(args(0))))
    val arm = spec("arm").str
    val catalog = ujson.read(Files.readString(Path.of(spec("catalog").str)))
    val depth = spec("knobs")("call_depth").num.toInt
    val limit = spec("knobs")("path_limit").num.toInt
    val loaded = mutable.Map.empty[String,Queries]
    def component(name: String): Queries = loaded.getOrElseUpdate(name, {
      val g = spec("graphs")(name)
      val start = System.nanoTime
      val cpg = CpgBasedTool.loadFromFile(g("graph").str)
      val read = System.nanoTime
      EngineWarnings.resetSkipped()
      X2Cpg.applyDefaultOverlays(cpg)
      new OssDataFlow(new OssDataFlowOptions()).run(new LayerCreatorContext(cpg))
      JsSrcCpgGenerator(FrontendConfig(),Path.of(".")).applyPostProcessingPasses(cpg)
      val semantics = if (arm == "J0") DefaultSemantics() else Pack.install(cpg, catalog)
      val done = System.nanoTime
      System.err.println(ujson.write(Obj("component" -> name, "load_s" -> ((read-start)/1e9),
                                          "overlay_s" -> ((done-read)/1e9))))
      new Queries(cpg, Path.of(g("root").str), limit, EngineContext(semantics,EngineConfig(maxCallDepth=depth)), EngineWarnings.skippedMethods)
    })
    for (q <- spec("queries").arr) {
      val row = try {
        if (q.obj.contains("skipped")) Obj("outcome" -> "unknown", "unknown_reason" -> "skipped")
        else {
          val left = component(q("left").str)
          val right = component(q("right").str)
          val src = left.anchors(q("source"))
          val dst = right.anchors(q("sink"))
          if ((left ne right) && src.nonEmpty && dst.nonEmpty)
            Obj("outcome" -> "not_confirmed", "source_nodes" -> src.size, "sink_nodes" -> dst.size)
          else right.answer(q,src,dst)
        }
      } catch {
        case NonFatal(e) =>
          e.printStackTrace(System.err)
          Obj("outcome" -> "unknown", "unknown_reason" -> "error")
      }
      row("candidate_id") = q("candidate_id")
      row("arm") = arm
      row.obj.getOrElseUpdate("prefilter_hits", ujson.Num(0))
      row.obj.getOrElseUpdate("paths", Arr())
      println(ujson.write(row))
      System.out.flush()
    }
  }
}
